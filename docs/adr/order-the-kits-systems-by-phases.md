---
type: Architecture Decision Record
title: Order the kits' systems by phases
description: One public UiPhase set enum in headless_ui, configured once, files every kit system into one phase of the frame, from reading input to the fades' final paint; the kits order phases, not pairs of systems.
tags: [architecture, schedule, systems]
generated:
  by: arkouda/0.8.0
  at: 2026-12-18T17:37:14Z
status: draft
lifecycle: proposed
deciders: [manuelmauro]
---

# Order the kits' systems by phases

## Status

Proposed

## Context

The kits' systems were ordered one pair at a time, plus a handful of
public sets: `InteractionSystems` (States, Looks, Newcomers),
`FadeSystems`, `NamingSystems`, `CarouselSystems`, `DropdownSystems` and
neon's private `DropdownLabelling`. Each fix placed its systems against
whichever ones it had to follow:

- displays and skins `.before(FadeSystems)`, until the fades moved to
  `Last` (#40);
- the parts' checks and locks `.before(InteractionSystems::States)`, after
  a choice drew its first frame unchosen (#38);
- pastel's labels `.before(NamingSystems)`, while neon's labels were left
  unordered against the naming;
- systems ordered against Bevy's sets one by one: `.after(InputSystems)`,
  `.before(PickingSystems::Last)`, `.after(MenuFocusSystem)`,
  `.before(UiSystems::Content)`, `.after(UiSystems::Layout)`, and so on.

Nothing said where a new system belongs, so each one was a fresh guess, and
a missing pair (neon's labels, the dropdown's lock) was only noticed when
the executor happened to run the pair the wrong way round. Some systems
also broke rules the frame depends on: `place_popups`, `scroll_into_view`
and `glow_edges` wrote layout inputs (`Node`, `ScrollPosition`, new nodes)
after layout, so layout picked them up only in the next frame.

How Bevy 0.20.1 orders its own sets decides what is possible:

- Picking turns pointer input into events, and fires their observers, in
  `PickingSystems::Hover`. Focus dispatch sends keys to the focused entity
  in `InputFocusSystems::Dispatch`. Both run in `PreUpdate`, after
  `InputSystems`.
- In `PostUpdate`, `MenuFocusSystem` runs after
  `VisibilitySystems::VisibilityPropagate`, which comes after transform
  propagation. It isn't ordered against `UiSystems::Prepare`.
- `UiSystems::Prepare`, `Propagate`, `Content`, `Layout` and `PostLayout`
  are chained weakly, so they are ordered only between systems that
  conflict.
- Layout reads `Outline` into `ComputedNode`, so a focus ring is a layout
  input.
- Bevy's UI accessibility systems run in `UiSystems::PostLayout`, and the
  tree is built in `AccessibilitySystems::Update`, after them.

## Decision

`headless_ui::schedule::UiPhase` is the one public set enum for the kits'
systems. headless_ui configures it, chained, once (each of its public
plugins makes sure of that), and every system of every kit crate in a
frame's schedules is, in each schedule it runs in, in exactly one phase
of that schedule (the release of focus under a fade runs in `PreUpdate`
and `PostUpdate`, in one phase in each). Kits order phases, not pairs of
systems. Inside a phase, two systems are ordered only where one needs what
the other has just done, and the code says why at each such ordering.
Two such orderings cross modules, each through a crate-private set: the
focus rings follow `LetGoOfFocus`, the two releases of focus (the fade's
and the carousel's), so no ring is drawn round focus let go in that
frame; and the drag areas' lifts (`grip::Lifts`: the scrolls', then the
swipes', each reading what the other's areas have the gesture under) go
before the sweep that lets go of what no area claims any more.

The phases, in the order they run:

| Phase | Schedule, and its place there | What runs in it |
|---|---|---|
| `Ready` | `PreUpdate`, after `InputSystems`, before `PickingSystems::Hover`, `PickingSystems::Last` and `InputFocusSystems::Dispatch` | kit state is made ready for this frame's input before Bevy fires its observers and copies the hovered widget's cursor to the window: lost drags and swipes are forgotten, and what they held let go, focus under a fade or on a carousel's page off the keys is let go, the game's writes to a cursor held at "not allowed" are held back |
| `Hovered` | `PreUpdate`, after picking's `generate_hovermap` and before its `pointer_events` (both in `PickingSystems::Hover`) | what each pointer is about to press or lift on is known, and no observer has heard of it: a control another button than the primary is about to press or lift on is held off for the frame |
| `Input` | `PreUpdate`, after `PickingSystems::Last` and `InputFocusSystems::Dispatch` | what picking and the window sent is read into kit state: drags end, flings are caught, the window's size class is followed |
| `Parts` | `Update` | kit widgets and their headless parts agree, and the parts' checks and locks (`Checked`, `InteractionDisabled`) follow what the parts say |
| `VisualStates` | `Update` | quick taps settle, and every `VisualState` is worked out |
| `Behaviour` | `Update` | what widgets do: popups open and close, carousels move, scrolls fling, fades tick, labels and displays show their values |
| `Looks` | `Update`, the kits' last | how widgets show what they now are: skins ease, content is painted, the palette's shared parts are lit, controls are named to screen readers |
| `Structure` | `PostUpdate`, before `UiSystems::Prepare`, `UiSystems::Stack` and `VisibilityPropagate` | the tree and layout inputs: nodes spawned, despawned or reparented, skins dressed, pages and popups placed, the text scale and safe area applied |
| `FocusRings` | `PostUpdate`, after `MenuFocusSystem`, before `InputFocusSystems::FocusChangeEvents` and `UiSystems::Layout` | focus that can't stay (under a fade, on a page off the keys) is let go, then focus rings are drawn |
| `BeforeLayout` | `PostUpdate`, in `UiSystems::Layout`, before `ui_layout_system` | the last word over what layout reads that the kit holds at a value: a game's writes to a focus ring's outline are held back, and the rings restyled |
| *Layout* | Bevy's `ui_layout_system`, in `UiSystems::Layout` | |
| `AfterLayout` | `PostUpdate`, after `UiSystems::Layout` and `UiSystems::PostLayout`, before `AccessibilitySystems::Update` | writes only for drawing or the accessibility tree, past layout's change detection: pattern layers cut and fitted to their laid-out nodes, a node held hidden from screen readers (`a11y::hide_again`) hidden again |
| `FinalPaint` | `Last` | focus rings held back from writes made after layout, and the fades: what a frame draws under a fade is dimmed, however late it came |
| *Extraction* | Bevy's render extraction | |

The rules every phase keeps:

- Nothing layout or visibility propagation reads is written after
  `FocusRings`, except past change detection (as `ImageRedraw` does),
  or to hold back what others wrote, in `BeforeLayout`.
  After layout, write only what is drawn or read by the accessibility
  tree.
- Order phases, not pairs of systems.
- A pass that needs the last word goes at a schedule boundary (the fades
  in `Last`).
- Each field has one owner, which writes it only when it really changes.
- Keep invariants in structure: relationships, required components and
  children, not systems that patch them up. The one sanctioned sweep is
  the drag areas' (`grip::let_go_of_strays`, see
  `follow-one-finger-per-drag-area`): a control several areas can hold
  is let go once none claims it, which no structure says, as a holder is
  counted per kind and `hold-back-what-others-write` rejects a
  relationship per hold.
- The phases are public, so a game orders its own systems against them.
  A system that changes a kit's widget from code (a carousel's page, a
  dropdown's choice, options or open state, a control disabled) goes
  before `Parts`, where the kits' widgets and parts take it up. One that
  reads what the kits did in the frame (a look, a label, a `ContentInk`)
  goes after `Looks`: `Looks` is the kits' last phase in `Update`, not
  the schedule's. One that spawns, despawns or moves a kit's widgets or
  their parts in `PostUpdate` (a carousel's pages, a skinned widget) goes
  before `Structure`, where the kits take up the tree: a page spawned
  after it is given its shield, and a skin dressed, a frame late. One
  that writes what layout reads in `PostUpdate`, a widget's `Outline`
  among it, goes before `UiSystems::Layout`, as Bevy has it. One that colours nodes in `Last` goes before `FinalPaint`.

Five phases were added to the design first agreed (Input, State,
Behaviour, Looks, Structure, Placement, the fades), and three systems
refiled. Each change is there because a placement the tests pin didn't
fit:

- **`Ready` before `Input`.** Bevy fires pointer observers in
  `PickingSystems::Hover` and key observers in `Dispatch`, and the kit's
  observers read its state there. A drag whose end never came must be
  forgotten before the new gesture's events reach the scroll and swipe
  observers (#24), and the control it held let go of, by the sweep run
  in `Ready` as well as in `Input`, so the new gesture's press on it
  isn't refused (#54). The two systems that forget them are also placed
  before `PickingSystems::ProcessInput`, which the rest of `Ready` need
  not be: a drag records the pointer that drives it, and a new touch's
  first drag must start from a forgotten state (#53). Focus on a node
  moved under a fade, or onto a page off the keys, late in the previous
  frame must be let go before Enter
  reaches it (#41, #47). A control put in a drag area is set to
  activate on a tap by observers as it comes there, not by a system (see
  `hold-back-what-others-write`). A game's write to the cursor of a
  widget that looks disabled must be held back before picking copies
  the cursor to the window in
  `PickingSystems::Last`, or the window shows the game's for a frame
  (#49); `Ready` is placed before `Last` itself, not only through
  picking's own chain, for apps that add the cursor without it.
  None of these can run after picking, as the rest of `Input` must.
- **`Hovered` between `Ready` and `Input`.** A right or middle click
  must do nothing to a kit control (#56), but Bevy's widgets take a
  press and a click of any button and read only whether the control is
  disabled. The kit has to hold the control off after picking knows what
  the pointer presses or lifts on (its hover maps) and before it sends
  the events, which `Ready`, before all of picking's `Hover` set, is too
  early for, and `Input`, after it, too late. The phase is ordered
  against picking's two systems themselves, not put in picking's
  `Hover` set, so it doesn't take on that set's run condition. With
  hover turned off in `PickingSettings` it still runs, and may refuse
  a control by a stale hover map for a frame; that is harmless, as
  `pointer_events`, in the same set, doesn't run either, and sends
  nothing to refuse.
- **`Parts` before `VisualStates`.** The visual state follows `Checked` and
  `InteractionDisabled`, which the parts' checks and locks write. When
  they ran after the looks, a new choice drew its chosen chip unchosen for
  a frame (#38). neon's dropdown sync writes its lock too, and was left
  unordered. One phase that runs before `VisualStates` covers them all.
- **`FocusRings` between `Structure` and layout.** The focus release and the
  rings have to run after `MenuFocusSystem`, so a menu opening onto a
  faded node loses its focus in that frame (#41). `MenuFocusSystem` runs
  after visibility propagation, which `Structure` must precede (a
  carousel's pages hide there), so they can't be in `Structure`. A ring is
  an `Outline`, which layout reads, so they can't follow layout either.
- **`BeforeLayout` inside Bevy's layout set.** A focus ring holds back
  the game's own writes to its outline (#55). Held back in `FocusRings`,
  a write from a game system ordered before layout but not against the
  phases could land after the hold, and be laid out: a ring of the
  game's width and offset, drawn in the ring's colour once `Last` held
  it back, on every frame for a game that writes its outline every
  frame. No phase placed before `UiSystems::Layout` closes that, since
  a game system ordered only before the set may still run after it.
  Inside the set, before `ui_layout_system`, every system ordered before
  layout has run, as Bevy has it for anything layout reads, and nothing
  else writes the outline before layout does. It is a phase of its own,
  so that the hold, too, is in exactly one.
- **`Structure` before `UiSystems::Stack`.** Bevy builds its UI stack,
  the order picking and drawing go by, in a set it orders against none
  of its others, so it may run before `Structure`, and leave out what
  `Structure` spawns until the next frame. A carousel page built while
  it slides out is given its shield in `Structure` (#62), and a press in
  the next frame reached the page under it, not the shield (pinned by
  `a_page_built_again_while_it_slides_out_is_shielded_at_once`).
- **`place_popups`, `scroll_into_view` and `glow_edges` in `Structure`.**
  The first two read the last frame's layout and write layout inputs
  before this frame's. A popup still shows first in the same frame as
  before, laid out where it goes and scrolled to its option (the popup's
  trace, which the old placement passes too). A row an arrow key moves to
  is scrolled into view in the key's frame, a frame sooner than before; a
  test pins it. Since something (a fling) may scroll the popup between
  the layout it measures and its own write, the scroll measures the row
  moved by that. `glow_edges` makes and takes away each area's glows,
  children laid out along its edges, and paints them in the
  `OverscrollGlow` a kit lights in `Looks`. In `Looks` too, nothing
  would order it after that, and a glow lit in a palette's first frame
  was painted in the default colour; in `Structure` a glow is laid out,
  in its kit's colour, in the frame it is lit (pinned by
  `a_pulled_edge_glows_laid_out_in_that_frame`). A colour a game sets
  after `Looks` shines in that frame too, which pins `Structure` over
  `Looks` whatever order the executor picks
  (`a_glow_shines_in_a_colour_set_after_the_looks`).

The names changed too. `State` became `VisualStates`, which no Bevy name
meets under a glob import (Bevy's `State<S>` does). `Focus` became
`FocusRings`, which doesn't read like `UiSystems::Focus` in `PreUpdate`.
`Placement` became `AfterLayout`, named for where it runs: pages and
popups are placed in `Structure`. The fades' phase is `FinalPaint`.
`AfterLayout` follows `UiSystems::PostLayout` as well as layout, since
`UiSystems` is chained only weakly: the faded node is hidden again after
Bevy's own accessibility systems write its node, with the last word
before the tree is built, and the pattern's corners don't race Bevy's
readers of `ComputedNode`.

The public sets this replaces are deleted rather than nested:
`InteractionSystems` (`States` becomes `VisualStates` and `Looks` becomes `Looks`.
`Newcomers` goes into `Looks`, since the skins paint all a widget's content
whenever its ink changes, so a newcomer ends the frame in the same ink
either way. That is now a rule on `ContentInk`: whoever writes a widget's
ink paints its content with it in the same system), `FadeSystems` (`FinalPaint`), `NamingSystems` (the naming is
in `Looks`, after every label `Behaviour` writes), `CarouselSystems` and
`DropdownSystems` (a game goes before `Parts`, or after `Looks`), and neon's
`DropdownLabelling` (`Parts`). This replaces the sets that *Kits share a
headless core* names for its look seam: the seam is now `VisualStates` and
`Looks`. Startup systems that make assets (pastel's tiles and swashes) are
not part of a frame and are in no phase.

## Consequences

- Where a new system goes is a question with one answer: what it reads and
  writes decides its phase. A test walks every schedule of each kit's app
  and fails on a kit system that isn't in exactly one phase of its own
  schedule. A second test puts a pair of probes, sharing a resource of
  their own, on either side of each phase boundary and each Bevy set a
  phase is placed against, and fails if the schedule leaves a pair
  unordered or runs it the other way round. `Hovered` is placed against
  two of picking's systems, not sets, which no probe can be put in: a
  third test reads the schedule's graph for a path from the hover maps
  to the phase and from the phase to the pointer events.
- About twenty pairwise orderings and six sets are gone. What is left
  inside phases is a short list of chains, each with its reason in the
  code.
- neon's labels and dropdown lock are now ordered where pastel's were
  already: the labels before the naming, and the lock before the visual
  states.
- A game that named a deleted set names a phase instead. The kits have no
  outside users who pin a revision, so nothing is kept for compatibility.
- A palette change made in `Update` now lights the focus ring and glow in
  the same frame (`Looks`, not `PreUpdate`). A text scale set in `Update`
  is applied before that frame's layout (`Structure`).
- Phases are coarser than pairs. A system that doesn't need to follow
  everything in the phase before it still does, which can add a sync
  point. Sync points are where Bevy applies commands. The per-frame counts
  in `screens` show no new work.
- One PR on another stack added a system and a set, and filed into a
  phase when the stacks met: #35 made the glows children of their area,
  run in `Update` in an `OverscrollSystems` set after the flings. The set
  is deleted, and the glow is in `Structure`, after `Looks` lights its
  colour (see above).
- Bevy's `menu_on_lose_focus` and `update_tablist_derived_state` read
  the focus in `PostUpdate` and are in no public set, so nothing orders
  the release of focus in `FocusRings` against them: a menu or tab list
  may see focus let go there a frame late.
- Some systems in one phase write the same component on different
  entities or fields (in `Structure`, the pages, popups, glows and
  pastel's dressing all write `Node`), or reach the same end in either
  order (`paint_newcomers` and the skins). Bevy reports them as
  ambiguous; none is a race in effect, and they are left unordered.
