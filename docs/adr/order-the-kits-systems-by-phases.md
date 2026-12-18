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
frame's schedules is in exactly one phase. Kits order phases, not pairs of
systems. Inside a phase, two systems are ordered only where one needs what
the other has just done, and the code says why at each such ordering.

The phases, in the order they run:

| Phase | Schedule, and its place there | What runs in it |
|---|---|---|
| `Ready` | `PreUpdate`, after `InputSystems`, before `PickingSystems::Hover` and `InputFocusSystems::Dispatch` | kit state is made ready for this frame's input before Bevy fires its observers: lost drags and swipes are forgotten, focus under a fade is let go, controls in a scroll are set to activate on a tap |
| `Input` | `PreUpdate`, after `PickingSystems::Last` and `InputFocusSystems::Dispatch` | what picking and the window sent is read into kit state: drags end, flings are caught, the window's size class is followed |
| `Parts` | `Update` | kit widgets and their headless parts agree, and the parts' checks and locks (`Checked`, `InteractionDisabled`) follow what the parts say |
| `VisualStates` | `Update` | quick taps settle, and every `VisualState` is worked out |
| `Behaviour` | `Update` | what widgets do: popups open and close, carousels move, scrolls fling, fades tick, labels and displays show their values |
| `Looks` | `Update`, last | how widgets show what they now are: skins ease, content is painted, the palette's shared parts are lit, controls are named to screen readers |
| `Structure` | `PostUpdate`, before `UiSystems::Prepare` and `VisibilityPropagate` | the tree and layout inputs: nodes spawned, despawned or reparented, skins dressed, pages and popups placed, the text scale and safe area applied |
| `FocusRings` | `PostUpdate`, after `MenuFocusSystem`, before `InputFocusSystems::FocusChangeEvents` and `UiSystems::Layout` | focus under a fade is let go, and focus rings are drawn |
| *Layout* | Bevy's `UiSystems::Layout` | |
| `AfterLayout` | `PostUpdate`, after `UiSystems::Layout`, before `AccessibilitySystems::Update` | writes only for drawing, past layout's change detection: pattern layers cut and fitted to their laid-out nodes, a faded node hidden again from screen readers |
| `FinalPaint` | `Last` | the fades: what a frame draws under a fade is dimmed, however late it came |
| *Extraction* | Bevy's render extraction | |

The rules every phase keeps:

- Before layout, write only layout inputs; after it, write only what is
  drawn (and pass layout's change detection by, as `ImageRedraw` does).
- Order phases, not pairs of systems.
- A pass that needs the last word goes at a schedule boundary (the fades
  in `Last`).
- Each field has one owner, which writes it only when it really changes.
- Keep invariants in structure: relationships, required components and
  children, not systems that patch them up.
- The phases are public, so a game orders its own systems against them:
  a system that changes a carousel's page or a dropdown from code goes
  before `Behaviour`; one that colours nodes in `Last` goes before
  `FinalPaint`.

Four phases were added to the design first agreed (Input, State,
Behaviour, Looks, Structure, Placement, the fades). Each is there because
a placement the tests pin didn't fit:

- **`Ready` before `Input`.** Bevy fires pointer observers in
  `PickingSystems::Hover` and key observers in `Dispatch`, and the kit's
  observers read its state there. A drag whose end never came must be
  forgotten before the new gesture's events reach the scroll and swipe
  observers (#24). Focus on a node moved under a fade late in the previous
  frame must be let go before Enter reaches it (#41). A control just put
  in a scroll must be set to activate on a tap before its first press.
  None of these can run after picking, as the rest of `Input` must.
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
- **`place_popups`, `scroll_into_view` and `glow_edges` in `Structure`.**
  They read the last frame's layout and write layout inputs before this
  frame's. A popup still shows in the same frame as before, laid out where
  it goes and scrolled to its option. A glow shows a frame sooner than
  before, because it is laid out in the frame it is lit. Tests pin both.

The public sets this replaces are deleted rather than nested:
`InteractionSystems` (`States` becomes `VisualStates` and `Looks` becomes `Looks`.
`Newcomers` goes into `Looks`, since the skins paint all a widget's content
whenever its ink changes, so a newcomer ends the frame in the same ink
either way), `FadeSystems` (`FinalPaint`), `NamingSystems` (the naming is
in `Looks`, after every label `Behaviour` writes), `CarouselSystems` and
`DropdownSystems` (a game goes before or after `Behaviour`), and neon's
`DropdownLabelling` (`Parts`). This replaces the sets that *Kits share a
headless core* names for its look seam: the seam is now `VisualStates` and
`Looks`. Startup systems that make assets (pastel's tiles and swashes) are
not part of a frame and are in no phase.

## Consequences

- Where a new system goes is a question with one answer: what it reads and
  writes decides its phase. A test walks every schedule of each kit's app
  and fails on a kit system that is in no phase, or in more than one. A
  second test runs a probe in every phase and in the Bevy sets they're
  placed against, and pins the order they run in.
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
- Two PRs on other stacks add systems and sets, and file into phases when
  the stacks meet: #35's `OverscrollSystems` (its glow, in `Update` after
  the flings, goes into `Looks`, and the set is deleted).
