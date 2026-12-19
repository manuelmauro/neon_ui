---
type: Architecture Decision Record
title: Hold back what others write
description: 'A whole component the kit overrides on nodes a game writes too (the fade''s Pickable and keys; a carousel''s keys off pages without the focus; InteractionDisabled held by scrolls, steppers, pagers, choices and dropdowns; the not-allowed cursor of a widget that looks disabled; a focus ring''s Outline, at the value the FocusRing resource gives; the ActivateOnPress, held off, and TapToActivate, held on, of a control inside a scroll), and the screen readers'' hidden flag of an AccessibilityNode (held by a fade, the HiddenFromScreenReaders mark and a carousel page off the keys), is held back through crate::hold: how a held node has a component (off, on, or at a value read from the world, which the owner of what it is read from moves held nodes to as that changes) is the component''s own policy, every holder of it on a node shares one record there (what the node would have without them, and the set of holders), which lands with the first holder and counts the holders by their own hooks, so that it counts exactly the holders on the node wherever anyone''s code runs, others'' writes are recorded and the latest put back once the last holder lets go, the kit''s own writes over a held value (another hold_back''s, a fade''s dimming, which holds the node back first) are marked as its own, and a holder lets go however it is taken off. The carousel takes a page off the keys by holding each node''s TabIndex and AutoDirectionalNavigation off, never through a TabGroup, and hides it from screen readers by holding each node''s hidden flag; the keys and the screen readers go with the focus.'
tags: [architecture, input, focus]
generated:
  by: arkouda/0.8.0
  at: 2026-12-18T17:36:38Z
status: draft
lifecycle: proposed
deciders: [manuelmauro]
---

# Hold back what others write

## Status

Proposed

## Context

Some widgets need a node they don't own to have a component their own
way for a while. A fade holds every node under it off the pointer, out
of the tab order, off the arrows and hidden from screen readers. A
carousel takes the pages it hasn't committed out of the tab order, and
should take them from screen readers too. A `Decoration` kept what
only decorates from screen readers.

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

`InteractionDisabled` had five writers in the kit besides the game, none
of which held the game's write back. A stepper took it off a key as the
value left the key's end, a pager off a step, a choice off its options
as it was unlocked, so a game's own lock on that part was lost. A neon
dropdown kept a flag of whether the lock was its own, and lost a lock
the game put on while its own was there. A scroll's hold kept its own
record (`HeldByScroll { locked }`), a public field a game could write,
and the dropdown had to know of it by name. The cursor was a sixth:
`interactive()` put the "not allowed" `EntityCursor` on as
`InteractionDisabled` came and the pointer back as it went, throwing a
game's own cursor away; and since a scroll's hold puts
`InteractionDisabled` on a control that keeps its enabled look, the
control showed "not allowed" while it looked enabled. Bevy 0.20.1's
picking (`bevy_picking`, `cursor.rs`, `update_cursor`, in `PreUpdate`
at `PickingSystems::Last`) copies the hovered entity's `EntityCursor`,
or its nearest ancestor's, to the window.

Screen readers met every page of a carousel: the one on show, the ones
sliding in or out, and the ones hidden off it. Bevy 0.20.1 builds the
accessibility tree (bevy_winit, `accessibility.rs`,
`update_accessibility_nodes`) from every entity with an
`AccessibilityNode`, whatever its `Visibility`, each under its parent
when that has one and under the window if not; AccessKit
(accesskit_consumer, `filters.rs`) leaves out a node marked hidden with
all under it. The hidden flag is a field of `AccessibilityNode`, and was
held by the fade (`anim/held.rs`) and by `Decoration`, each by a rule of
its own, each knowing of the other by name: a third holder would have
had to be taught to both.

The focus rings were a seventh. `update_focus_rings` put the ring's
`Outline` on each lit indicator and took the `Outline` off every other,
so a game's own outline on any interactive widget was lost as soon as
focus moved anywhere, and one written while the ring showed was
overwritten. The ring isn't a constant: it is what the `FocusRing`
resource says, which a kit restyles with its palette. And the fade dims
it: a fade's colour writes (`anim/colours.rs`) mark the `Outline`
changed, since Bevy 0.20.1's UI extraction redraws a node only for a
change (`extract_uinode_changes`, bevy_ui_render), so a hold that knows
a write by its change tick would take the fade's dimming for the game's
outline. Bevy's layout reads the outline too (`ui_layout_system`, the
`ComputedNode`'s outline width and offset).

A scroll was an eighth. A control given `ActivateOnPress` inside a
`Scroll` must activate on a tap there, or a drag couldn't start on it,
so `tap_inside_scrolls` took its `ActivateOnPress` off and put a
`TapToActivate` on, once, as it was given one inside a scroll. Moved
out of the scroll, the control never had either back: it tapped for
good, with a tap the game never gave it. Moved into one, it kept
activating on press, since only a control given `ActivateOnPress` was
looked at, and every frame looked.

A first cut kept a record per holder for the keys and for a value, and
a shared record only for the lock. That needed three traits, three
record types and three ways to register, each with its own lifecycle; it allowed one holder of a
value only, since two would each take the other's held value for a
write; and a holder's count could drift from the holders on the node,
as a public holder taken off by hand left the node locked for good.

The shared record that replaced it still counted a holder by its own
steps, not by the holder: the first holder put the record on, counting
itself, held the node, and only then was put on the node; the last was
taken off, then counted out at the next command flush. Each of those
writes runs others' code, and between them the record and the node
disagreed. Code that follows what is held, run there, went by the node
and found it wrong. A button with no cursor of its own, unlocked by a
game's observer of the "not allowed" cursor put on it as it was locked,
had its cursor's hold let go of while the hold wasn't on the button yet;
the hold went on after, and the unlocked button showed "not allowed" for
good. A control moved out of its scroll as its press was taken off
tapped for good, a dropdown that stopped being one as it was locked
stayed locked, and a key moved off its carousel page as it went off the
keys stayed off them, alike. A node marked `HiddenFromScreenReaders`
again from an observer of its mark coming off was shown, marked: the
mark put back found itself still counted, and the count went after. Put
the holder on first and count it after, and a let go from the hold's
own writes finds it not counted, and the record holds the node for a
holder gone.

## Decision

- `crate::hold` holds the one model for what the kit holds on a node
  another writes too: a whole component, and one field. How a held node has the component is the
  component's own policy (`Holdable::HELD`, a `HeldAs`), not the
  holder's:
  - **off** the node (`TabIndex`, `AutoDirectionalNavigation`: the
    `Keys`): a write is an insert, seen by an `Insert` observer and
    taken off again at once;
  - **on** it, a marker (`InteractionDisabled`): a write is an insert,
    seen by an `Insert` observer, or a removal, seen by a `Remove`
    observer and put back at the next command flush;
  - **at a value** (`Pickable` at `IGNORE`, `EntityCursor` at "not
    allowed", a ring's `Outline` at the ring): a write is a change, seen
    by change tick when it is next held back, which its reader
    schedules before it reads the component (`hold_back::<T>`: the
    fade's in `Last` before it dims, the cursor's in `PreUpdate` before
    picking, the ring's in `UiPhase::FinalPaint` before it is drawn; the
    ring's in `UiPhase::BeforeLayout` just before layout, which follows
    `FocusRing` too; and the fade's of each ring it dims), or a removal,
    seen by a `Remove` observer and put back at the next command flush.
- The value is read from the world (`HeldAs::at(fn(&World) -> T)`) as
  the first holder takes a node over (`Held<T>`'s `Record::record`),
  and kept in the node's record, which `hold_back` holds the node at: a
  constant (`|_| Pickable::IGNORE`), or what a resource says, as a ring
  is held at what `FocusRing` says. The resource's owner follows it:
  as it changes, it moves every record and node held to the value it
  now gives (`Held::hold_at`, which `focus::hold_rings_back` calls),
  writing only where that differs. Only a component held at a value
  names where the value comes from; one held off or on has nothing to
  name, and nothing is made for it.
- Every write of the kit's to a held node is marked as its own in the
  record, by its tick, so that no reader of the record takes it for
  another's: those made from a command (taking a node over, holding it
  anew after a removal), those `hold_back` makes (so that it can run
  before each of several readers, one instance not taking another's
  write for a game's), and those of a kit system that writes over the
  held value as it reads it (`Held::write_over`): the fade dims a held
  ring's colour. `write_over` holds the node back first, as `hold_back`
  does, then has the system write, then marks the write as the kit's,
  so a game's write made since the fade last ran, wherever it ran
  against `UiPhase::FinalPaint`, is recorded before the fade finds it,
  not dimmed and taken for the fade's. Nothing orders the fade against
  the ring's other holds.
- Since the held value is the component's, every holder of it on a
  node holds it alike, and they share one record of it there
  (`Held<T>`): what the node would have without any of them (the latest
  write by anyone else, or what it had), the tick of the kit's own last
  write, and the set of holders, by component id.
  The first holder puts the record on and then writes the held value;
  the last one to let go takes the record off and puts back what it
  says. Any
  number of holders hold any component, each knowing nothing of the
  others, and the record can say whether the node would have it without
  one named holder (`Held::has_without`).
- The kit's own writes to a held node made from a command move the
  world's change tick on, so that a write straight after isn't taken
  for the kit's. Each system run has its own tick, so one made by a
  system is told from anyone else's. The record never leaves the node
  while it is held, and is on it before the kit's first write there:
  what that write sets off (a game's observer of it, run as the write
  is made, and the commands it queues, run at the write's flush) meets
  a held node, so a write it makes is seen as any write while held is.
  A value the kit puts on a node that had none is the one write a
  tick can't tell: Bevy runs an observer of the insert at the tick the
  world is at, which the insert was made at, and a hook is no system at
  all, so a write either makes in place lands at the kit's own tick.
  Its commands land later and are told by tick. The kit tells a write
  in place by its value instead (`HeldAs::At`'s `same`, for which a
  value held is `PartialEq`): a node that has, once the insert is
  made, other than what it is held at was written, and that write is
  recorded and held back at once. One that writes the value held looks
  as the kit's, as a write past change detection does.
- Any change the kit makes to a node's components can run others' code:
  observers of what it changes, observers of any change (with no
  component), and commands they queue or that were queued before and
  are flushed by it. That holds for the record put on and taken off as
  much as for what is held and put back. Any of it may despawn the
  node. The kit then stops and leaves it alone: its record goes with
  it, nothing is put back, no holder is told of, and what was still to
  be held or put back there, another component of the same holder's or
  the holder itself, isn't. Each step that changes the node says
  whether it is still there (`hold::Gone`, a `Result` each step
  passes on with `?`), so a step added later can't carry on unchecked.
  A caller that writes to the node before it holds it (a scroll takes
  the press off the control it holds) hands on a node that may be gone,
  and `hold_with` leaves one gone alone.
- A holder is a marker component on each node it holds (`Holder`,
  naming the components it holds: one, or a tuple), put on by `hold`
  and taken off by `let_go`, or by anyone, any way: by the game, with a
  bundle, with the node.
- The record, the holders and the held value agree wherever a game's
  code or the kit's runs: **a node's record of a thing held counts
  exactly the holders of it on the node**, and is on it while any is.
  It holds by construction, not by the order of the kit's steps. Each
  holder requires its records (`hold::register` registers them as
  Bevy required components), so they land on the node in the same
  insert as the holder, however it is put on. Its own hooks count it:
  `on_add` (`hold::seized`) counts it in, `on_remove` (`hold::released`)
  counts it out, and nothing else writes the count. Bevy 0.20.1 runs a
  component's `on_add` hooks before any observer of its insert and its
  `on_remove` hooks after every observer of its removal
  (`bundle/insert.rs` `after_insert`, `bundle/remove.rs`), with no code
  between either and the change. Code that follows what is held (the
  cursor follows the lock, a scroll's taps follow the press, a
  carousel's keys follow the pages, a dropdown's lock follows the
  dropdown) can go by the holder on the node or by the record: they are
  the same.
- What a hook can't do, it queues, in the order the change was made,
  at the command flush the change makes: the first holder records the
  node in the record that landed with it (empty until then: `Stage` of
  `hold::Holders`) and has it held (`Record::hold`, once per record;
  what the node has then is its own still, so it is recorded again, as
  a game's observer of the holder landing may have written it in
  place); the last to go has the record taken off and what it says put
  back, unless a holder has come again by then, which finds the node
  held; and every change of holders is told of (`holders_changed`). So
  a holder taken off from the hold's own writes lets go and the node is
  as it was, and one put back from an observer of its going holds on. A
  record whose last holder has gone is let go of at the next command:
  until then it is held, and a write to it is seen as any write while
  held is.
- How holders share a record on a node is written once, whatever is
  held (`hold::Record`, with `hold::count` and `hold::uncount`, called
  from the hooks). What a record keeps of the node, how it holds and
  puts back, and how others' writes are seen are each kind's own:
  `Held<T>` for a whole component, and one record for the one field
  held. The record is taken off before what it says is put back, so
  that what is put back isn't seen as a write. The fade's colours are
  held by a rule of its own (`ColourTracks`, on `Faded`), which the
  fade puts back before it lets go.
- That field is the screen readers' hidden flag of a node's
  `AccessibilityNode` (`a11y::HiddenFlag`), held set. Its record
  (`HeldHidden`) keeps whether the node would be hidden without any
  holder. The first holder hides the node; the last to let go shows it,
  unless it would be hidden without them. Another field would need a
  record and a way of seeing writes of its own. A write to the flag
  can't be told from a write to the node's label by change tick, so a write is known by its value: an
  accessibility node put on a held node is recorded as it came and
  hidden, and a held node found shown before Bevy builds the tree is
  recorded as shown and hidden again (`hide_again`, in `UiPhase::AfterLayout`,
  after Bevy's accessibility systems write the nodes and before the tree
  is built, which registering the flag schedules, since its reader is
  always Bevy's; it visits only the nodes whose accessibility node was
  written, so a settled frame costs nothing there). Its holders are a
  fade, a node marked `HiddenFromScreenReaders` and a carousel page off
  the keys; the node is read only when none holds it.
- Since a write in place that hides a held node can't be told from the
  hold's own, a game hides a node by holding it, not by writing the
  flag: `a11y::HiddenFromScreenReaders` is the public holder of the
  flag, which composes with the others like any holder. It replaces
  `Decoration`, which did the same thing under a name that said only
  why: a decoration is marked by it too. It holds as it is put on, as
  every holder does. The mark needs the kit's plugin (`HeadlessUiPlugin`
  or `AnimPlugin`, each of which registers it) to bring its record and
  see writes; it names the hooks itself, and put on without the plugin,
  it lands with no record and panics in every build, naming the plugin,
  rather than hide half of what it should.
- `hold::register::<H>` readies a holder, once however many plugins
  call it: its required records and its hooks, which Bevy takes only
  before the holder is first spawned; and what sees others' writes to
  each thing held, once however many holders hold it (by one mark per
  holder and per thing, `hold::first_registration`). A kit holder put
  on unregistered trips a debug assertion. The swipe holds controls by
  `HeldByScroll`, so the headless plugin registers it as the scrolls'
  does.
- The kit's holders of `InteractionDisabled` are a scroll's or swipe's
  hold on the control it took the gesture from (`HeldByScroll`), a
  stepper's key at its end, a pager's step with nowhere to turn, the
  options of a locked `Choice`, and a `Dropdown` whose `disabled` is
  set. The headless `Dropdown` has the `disabled` field, as `Choice`
  does; a neon dropdown keeps its own in step with it both ways, as it
  does `selected` and `open`. `HeldByScroll` is public to read, has no
  state and can't be made outside the kit; taken off, it lets go.
- A part is held exactly while its reason holds, worked out from the
  part up in each frame something it goes by may have changed: a key
  while the stepper nearest around it is at the key's end, a step while
  the pager nearest around it has nowhere to turn it, an option while it
  is a child of a `disabled` choice. Each part's check runs in a frame
  its owners changed (by their change ticks), or a part, an owner or any
  node's parent was put on or taken off since it last ran (`Insert` and
  `Remove` observers mark one resource changed, `PartsMoved`, which the
  checks read by its tick). A key's and a step's way are immutable
  components, so they are given anew only by an insert, which is seen. A
  holder left on what is no longer a part is let go of by the same
  check, and a dropdown's as `Dropdown` is taken off.
  A scroll's hold on a control that no scroll or swipe around it holds
  any more (moved out mid-drag, whose drag end, heard through the
  control's ancestors, can't come) is let go of after the drags end in
  `PreUpdate`.
- A widget's cursor is held at "not allowed" exactly while it is
  interactive and looks disabled: locked, unless only a scroll's hold
  locks it, which it does only to refuse the release, and then only
  while it would be locked without that hold (`looks_disabled`, which
  the look uses too). When that ends, or the widget stops being
  interactive, the game's latest cursor is put back. It is held by
  `LooksDisabled` on the widget, which is there exactly while the
  cursor's record counts it, and held and let go of at the command
  flush after anything it goes by changes: the lock
  or `Interactive` put on or taken off (`Insert` and `Remove`
  observers), or a holder of the lock joining or leaving its record
  (`Holdable::holders_changed`, since nothing else marks that). So it
  follows a lock before picking next copies the cursor to the window
  (`UiPhase::Ready` holds back the game's writes before that), and the
  window shows a lock made between frames in the frame it is first
  seen. The pointer `interactive()` gives is only the one it starts
  with.
- A focus ring is held by `focus::Ringed` on each lit indicator: its
  `Outline` at the ring. `update_focus_rings` puts the holder on where a
  ring comes, and takes it off where one goes, only as the focus, its
  visibility or the indicators change (an indicator's marker put on
  rings it at once, and one taken off lets go of its ring at once); a
  ring restyled is followed by its hold.
  The hold runs in `UiPhase::BeforeLayout`, inside Bevy's
  `UiSystems::Layout` just before `ui_layout_system`, so that a write of
  the game's ordered before layout, as Bevy has every write layout
  reads, is held back before it is laid out, wherever it runs against
  the kit's phases.
- A control inside a scroll that would activate on press is held by
  `scroll::TapsInScroll`: its `ActivateOnPress` off, and its
  `TapToActivate` on. Inside a scroll is under one by `ChildOf`, which a
  drag comes up through. It is held exactly while it is inside a scroll
  and has `ActivateOnPress`, or would without the hold:
  `tap_where_scrolled` applies that rule to a subtree whenever a control
  is given `ActivateOnPress`, a node is given a parent or made a root,
  or a `Scroll` is put on or taken off a node, at the next command
  flush; and the walk is made only while some control would activate on
  press. These are observers, not systems: no phase has a part in it.
- Putting a tab of Bevy's `TabList` back on the keys marks the list's
  `SelectedTab` changed (`Holdable::put_back` of `TabIndex`): Bevy
  0.20.1's `update_tablist_derived_state` (bevy_ui_widgets, `tabs.rs`)
  works out a list's roving index and selection only from tabs with a
  `TabIndex`, and only when something it watches changes, which an
  index put back is not.
- What a holder holds a node for is its own, but what counts as under a
  node is the kit's `UiTree` (see `popups-are-roots-under-their-owner`):
  a node's popups are under it for the fade and the carousel alike.
- A carousel takes every page but the one with the focus off the keys
  by holding the keys off every node on it, the page included. That
  covers whatever comes there later, popups included, and a carousel on
  such a page. It never touches a `TabGroup`. The page with the keys is
  the committed page once the pan is half way to it, and until then the
  page nearest the pan on the way there, from the page it is leaving: on
  a slide of one page, the page it is leaving; on a jump past pages,
  each page passed as it is the nearest the pan, never a page gone off
  the carousel while one on the way shows. The keys go with the focus,
  so the focused node is never off them: the focus is let go as its page
  hands them on, and only the committed page's `CarouselFocus` takes it. A node is held exactly while it, or anything it is
  under, is a page marked `Parked`. `hold_where_parked` applies that rule
  to a subtree whenever a page is parked or given the keys; whenever a
  node is spawned or moved onto or off a parked page, as a child or a
  popup (`Insert`/`Remove` of `ChildOf` and `PopupOf`); and a page moved
  into or out of a carousel is parked or let go of as it moves. Each of
  these is applied at the next command flush.
- The carousel's holder of a node on a page off the keys holds its
  hidden flag too, with its keys: screen readers meet the page with the
  keys and the focus, and no other. A page sliding in or out shows, but
  isn't met until it has the keys: the screen reader's focus is the
  keyboard's (Bevy hands AccessKit `InputFocus`), so the page it can
  be on is the page it reads. Hiding only the pages off the carousel
  would leave a page that shows, but can't be focused, read beside the
  focused one, and from half way the page that has lost the focus.
- Focus on a node off the keys is let go, in `PostUpdate` after the
  pages are placed and in `PreUpdate` before keys are sent, as the fade
  lets go of focus under it.
- Pointer input is left to the carousel's own shields, which follow the
  committed page at once. They are entities the carousel spawns and
  owns, so there is no second writer.

What this does not cover, held by a rule of its own:

- **Colours** the fade dims, multiplied through nested fades each frame
  (`ColourTracks`). They lie over what the hold holds: the fade dims a
  held ring as it shows, and puts back what the hold left once it is
  taken away.

## Consequences

- A game's tab groups on or in a page are its own: Tab passes a page
  off the keys by whatever groups are there, and a page given the keys
  keeps the group the game gave it.
- A page sliding in or out is off the arrows too. Before, it was only
  out of Tab.
- During the first half of a slide, the page going away keeps the keys
  and the focus, and the page coming in, though it takes taps, is off
  the keys until the pan is half way to it.
- A holder taken off from a game's code that the hold's own writes run
  lets go, and the node is as it was: a button unlocked from an
  observer of its cursor held at "not allowed" shows its own cursor; a
  control moved out of its scroll as its press is held off activates on
  press; a dropdown that stops being one as it is locked is unlocked; a
  key moved off its carousel page as it goes off the keys is on them.
  One put back from an observer of its going holds on: a node marked
  `HiddenFromScreenReaders` again as its mark comes off stays hidden.
- Each holder's insert brings its records and runs one more hook, and
  each removal one more; a record is let go of at the command flush
  after its last holder goes, as before. A holder must be registered
  before it is first spawned.
- A game that despawns a node from an observer of what the kit writes
  there as it holds it or lets it go (a key taken off or put back, a
  lock, a value, a press taken off a control a scroll holds, or any
  insert or removal at all) despawns it, and the kit goes on with every
  other node. One that writes the
  node again from there has its write seen as any write while held: a
  key put back as the keys are taken off is held off and is the node's
  after; a lock or a value taken away as it is put on is held anew; a
  value written over as it is put on, in place or by a command, is held
  back and is the node's after.
- A key that a game writes on a held node is recorded and is the node's
  once it is let go. One that a game takes off a held node can't be
  seen, because the node has none, so the one from before comes back.
  The same goes for a key that comes with a component the game puts on
  a held node because that component requires it (Bevy's `Tab` requires
  `TabIndex(-1)`): it is recorded as the latest write, over one the game
  made before.
- An insert that inserts nothing on a held node that has the component
  (`insert_if_new`, `try_insert_if_new`, or a component that requires
  it) makes no `Insert` and leaves no change tick, so it is not seen: a
  game that asks for a lock "if there is none" on a node the kit holds
  locked gets none once the kit lets go.
- A game's lock on a stepper's key, a pager's step, a choice's option or
  a dropdown is the part's whatever the kit does: put on or taken off
  while the kit locks the part, it is the part's once nothing in the
  kit holds it. A lock the game takes off a part the kit still holds is
  put back at the next command flush, so for that moment the part is
  unlocked to `Remove` and `Add` observers.
- A part the game moves, reuses or strips is held or let go of by the
  next frame's check, and a control moved out of its scroll mid-drag by
  the end of that frame's `PreUpdate`. A frame in which a part, an owner
  or any node's parent came or went, or an owner changed, costs a walk
  up from each stepper key and pager step and a look at each choice
  option's parent; during a drag, a look at the held control's
  ancestors. A settled screen costs none of it: the checks read a tick
  and the owners' change ticks, and the cursor is held by observers.
  Every `ChildOf` insert or removal, and each of a part's or owner's,
  runs one more observer, which only marks `PartsMoved`.
- A control a scroll holds off looks disabled, and shows "not allowed",
  exactly while it would be locked without the hold. A control already
  locked when a drag starts on it is held too.
- A game's cursor on a control is the control's whenever it doesn't look
  disabled, whatever it wrote meanwhile; one it took away then is gone
  after. One a game writes in `PreUpdate`, before picking reads it but
  after the kit holds it back, shows for that frame. A holder of a value
  that lets go puts back what was recorded only if the component is
  still as the kit last wrote it: one changed since is a write
  `hold_back` hasn't seen yet, made after its last run and before the
  let go is applied, and stays. So no reader orders its let go against
  its `hold_back`.
- A game's outline on an interactive widget is the widget's whenever its
  ring doesn't show, whatever it wrote meanwhile; one it took away then
  is gone after. One written before layout is held back before it is
  laid out; one written after, before `UiPhase::FinalPaint`, before it
  is drawn. One written in `Last` after `FinalPaint` is drawn in that
  frame, in its own colour around the ring as laid out, and held back
  in the next. A ring restyled while it shows is followed
  at once. Each frame looks at the change tick of each lit ring's
  outline, twice; nothing else.
- A control that activates on press taps inside a scroll, however it
  came there, and activates on press again once out of it, with the tap
  it had, or none; what the game wrote to either meanwhile is its own
  then, but for a removal of its `ActivateOnPress`, which is held off
  the control, so the removal finds none and can't be seen: the game
  takes it away once the control is out. Every `ChildOf` and `Scroll`
  insert or removal runs one more observer, which queues work only
  while a control in the world would activate on press; that work walks
  the node's ancestors and subtree.
- Screen readers meet only the page with the keys. During the first
  half of a slide, the page coming in is on show but not read; from half
  way, the page going away is on show but not read.
- A node the game hid from screen readers stays hidden as a fade, the
  mark or a carousel lets go of it; one it showed, or gave a new
  accessibility node, while one of them held it is shown after. One it
  hid in place while held looks as held, so is put back as recorded
  before: a game keeps a node hidden by marking it
  `HiddenFromScreenReaders`, which holds whatever else does. Taking the
  mark off puts the flag back as the node would have it without the
  mark, not always shown.
- Every `ChildOf` and `PopupOf` insert or removal runs one more
  observer. It walks the node's ancestors and queues work only under a
  parked page, or for a held node, as the fade's newcomer observers do.
