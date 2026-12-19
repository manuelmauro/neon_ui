---
type: Architecture Decision Record
title: Follow one finger per drag area
description: 'A scroll, swipe or carousel follows one finger (a pointer''s primary button; other buttons drag nothing and activate no control) at a time and hands its drag to a finger left on it as that one lifts or is cancelled; once an area has the gesture, every finger on it is part of it: the controls under them are held off, and areas inside it take none; ends are matched by finger, not by where picking sends them; and an area only claims the controls it holds off, which one sweep lets go once no area claims them.'
tags: [architecture, input]
generated:
  by: arkouda/0.8.0
  at: 2026-12-18T23:35:39Z
status: draft
lifecycle: proposed
deciders: [manuelmauro]
---

# Follow one finger per drag area

## Status

Proposed

## Context

The kit's drag areas are the `Scroll`, the `PageSwipe` and the carousel
that pans from one. Each read every `PointerDrag` that reached it as its
own, and ended on any finger's end. With two fingers on one area:

- the area moved by both fingers' moves added together, so a resting
  second finger doubled a list's speed and made a carousel jump;
- either finger's lift or cancel ended the drag for both: lifting the
  second finger stopped the first one's scroll, and a page turned, or a
  carousel committed, as the second finger lifted mid-swipe;
- a finger landing on a list already scrolling pressed the control under
  it and tapped it on lift, where a phone presses nothing;
- every mouse button dragged, as picking reports a drag for each: a
  right- or middle-button drag scrolled a list, turned a page or panned a
  carousel, which no desktop list does, and two buttons dragging together
  counted twice;
- every mouse button activated a kit control, as Bevy's widgets take a
  press and a click of any button: a right click activated a button,
  toggled a checkbox and chose a radio button, at rest or on a row of a
  moving list, where no desktop control answers anything but its
  primary button.

Ends were missed, too. Picking sends a drag's end to the control the drag
started on, which a game may have rebuilt or despawned since, a release
to what the finger hovered the frame before, and a cancel to what it
hovers, if anything. An area that waited for its end to reach it could
stay stuck. Nested areas made it worse: a second finger on a list inside
a swipe that had the gesture scrolled the list, and once the swipe was
handed to that finger, the list kept its drags and the swipe froze.

The platforms agree on the model. Android's `RecyclerView` and
`ViewPager` track one active pointer and pick another on
`ACTION_POINTER_UP`; a `ViewPager` that drags intercepts every pointer,
so nothing inside it sees them. iOS pans go on while any touch remains.

## Decision

A drag area follows one finger, a pointer's primary button held down (a
touch, a pen or the mouse's left button: picking reports every touch as
primary), recorded in a `Grip`. A pointer's other buttons are no fingers:
their drags move no area, a control under one isn't held off by the
area, and its press catches no fling.

A pointer's other buttons activate no kit control either, at rest or
under a gesture, as on a desktop: a right or middle click on a button,
a checkbox or a radio button does nothing to it, and a game that wants
one (for a context menu) reads it from picking. Bevy's widgets take a
press and a click of any button and read only whether the control is
disabled or pressed, and their observers run in no order the kit can
rely on. So before picking sends a frame's pointer events, the kit
holds off each control another button is about to press or lift on, for
that frame (`refuse_other_buttons`, with a holder of its own,
`grip::UnderAnotherButton`): disabled, looking enabled, its press kept,
as the primary may be down on it. It is let go once the events are
sent, with a press no finger holds down any more. The refusal is the
grip's, in the plugin every drag area brings (`GripPlugin`), so it is
there with the headless widgets alone as with the whole kit.

1. **One finger moves the area.** The area follows the finger its drag
   starts with (or the one that catches its fling). Another finger's
   drags don't move it, and its lift doesn't end the drag.
2. **Once the area has the gesture, every finger on it is part of it.**
   A list has the gesture once it scrolls, a swipe once its drag goes
   sideways. A finger landing on the area then doesn't tap the control
   under it: the control is held off until that finger lifts. So is the
   control under each finger already down on the area as it takes the
   gesture. Another finger's drags on it go no further: the areas around
   don't take them.
3. **Areas inside one with the gesture take none.** An area that hasn't
   taken the gesture doesn't take one while an area around it has one:
   the drag goes on to that area.
4. **Hand over, don't ignore.** When the finger followed lifts or is
   cancelled while another is down inside the area, the earliest pressed
   of them carries the drag on from where it is: nothing flings, no page
   turns, a carousel stays grabbed, and the speed is measured afresh.
   Before the drag has picked its way, the new finger's own drag picks
   it. Fingers pressed at one instant (picking stamps a frame's presses
   alike) go in a fixed order. The drag isn't handed to a finger on an
   area inside it that has the gesture: that finger is part of the inner
   area's gesture (rule 2), even before the inner area has taken it in
   the frame both lift in, as a list's lifts are seen to before a swipe's
   inside it. No other area can have the gesture under a finger down
   inside this one but one around it, and then this one takes no gesture
   (rule 3): it may follow that finger, which drives nothing here. So the
   areas with the gesture as the frame's lifts start are all the rule
   goes by: lifts never give an area a gesture.
5. **Ends are matched by finger.** Each area reads every release and
   drag end, wherever picking sent it, and keeps its own fingers'. A
   finger picking no longer has down, with neither heard, was cancelled.
   A touch the platform lost (see `touch_lost`) is cancelled too, as soon
   as a touch event shows it, through the same lift path: a lost finger
   is handed over or ends the drag like any cancelled one.
6. **Areas claim, one sweep lets go.** A grip records the controls its
   area holds off, each with the finger on it, and the area puts the hold
   on as it claims one. No area lets go of a control itself: one sweep
   over every area, after all have taken and dropped their claims for the
   frame, lets go of each held control no area on its path claims. Two
   areas may hold one control, and it is let go once the last of them
   drops it.

Rejected:

- **Ignore every other finger.** The suggested fix. A finger left on the
  list would go dead once the first lifts, where both platforms carry
  the drag on.
- **Every button a finger.** What picking reports, and what the areas
  first did: two buttons of a mouse were two fingers, and a right-button
  drag scrolled. No platform drags a list by any button but the primary.
- **Leave another button's click to the control.** With other buttons no
  part of a gesture, Bevy's widgets activated the row a right click hit
  on a moving list. No desktop control answers its other buttons.
- **Strip the press another button leaves.** Bevy clicks a button only
  if pressed, but toggles a checkbox and chooses a radio button whether
  pressed or not, and activates one given `ActivateOnPress` as the button
  lands. Only a control disabled before the event refuses all of them.
- **Hold for as long as the other button is down.** The primary's taps
  on the control would be refused all that time.
- **Sum or average the fingers' moves.** What the areas did, and what no
  platform does for a list or pages.
- **Each area lets go of what it held.** Simple within one area, wrong
  across two: the first to drop a shared control enabled it while the
  other still held it under a finger.
- **Each area a holder of its own.** Holders are counted per component
  kind, so a holder per area would need a relationship from each area's
  hold to the control, which `hold-back-what-others-write` rejects
  (`Add` and `Remove` observers miscounting, an entity per hold). The
  grips count their claims instead, and the sweep asks them.

## Consequences

- Every drag area the kits add (a slider, a dropdown's drag, a game's
  own area through the kit) follows these rules through `Grip` and
  `Fingers`, or says why not. What the areas share lives in one module,
  `grip`: the grip and the fingers, the hold and the claims, the sweep
  and its plugin (`GripPlugin`, added once by the scrolls' plugin and the
  headless parts' alike). `DragAreas` lists the kinds of area once, so a
  new kind is added there, and every rule that goes by all of them (which
  area has the gesture under a finger, which claims a control) sees it.
- The areas read picking's `PointerState`, which `InteractionPlugin`
  keeps (every game has it through `DefaultPlugins`); the kit's plugins
  init it, and its tests keep it as picking would, or drive picking
  itself.
- `follow_fingers` (scrolls), `end_swipes` (swipes) and the sweep
  `let_go_of_strays` run in that order in `UiPhase::Input`, after
  picking, by the crate-private sets `grip::Lifts`: the first two each
  read what the other's areas have the gesture under.
  `forget_lost_drags` and `forget_lost_swipes` run in `UiPhase::Ready`,
  before `PickingSystems::ProcessInput` (see
  `order-the-kits-systems-by-phases`), and the sweep runs after them
  there too, before picking sends the frame's pointer events: a new
  touch under a lost one's id may press the control the lost one held,
  and must find it let go.
- A drag area copied mid-drag (`ScrollDrag` or `PageSwipe` cloned)
  starts at rest: the drag and the fingers on it are the original's,
  whose events picking sends along the original's path, so the copy
  would only act on their lifts. A copied `Overscroll` is lit as the
  original is but not pulled: nothing holds the copy's pull, so it
  fades from there, as after a drag's end.
- Another button's hold is per frame, as Bevy's widgets read one state
  for all of a frame's pointer events: a primary press or lift on the
  same control in the very frame another button lands or lifts on it is
  refused with it, and so may be Enter or Space on it that frame (Bevy
  dispatches keys in no order against picking). Making it exact takes
  Bevy's widgets reading the button.
- A control held off doesn't activate on its lift. One given
  `ActivateOnPress` would activate as the finger lands, before any area
  can hold it, so inside any drag area (a scroll, a swipe, a carousel's)
  the kit holds it to a tap, for as long as it is there
  (`grip::TapsInDragArea`, in `hold-back-what-others-write`), with the
  rescue of a tap picking misses (`activate_missed_taps`). Both are the
  grip's, in the plugin every drag area brings, so a swipe area under
  the headless widgets alone holds its press controls to a tap too.
- The hold is `HeldByDragArea`, one stateless holder of
  `InteractionDisabled` (see `hold-back-what-others-write`), counted once
  per node however many areas claim it. The claims live in the grips; an
  area claiming a control puts the hold on (a control held already is
  left as it is), and the sweep asks each area on a control's path
  whether its grip claims it. That ADR records the pattern: a holder kind
  with several claimants per node is kept by a sweep over the claimants.
- A game that takes the hold off a control mid-drag has its way until
  every finger claiming it lifts: no new claim, a finger's or another
  area's, holds it again meanwhile (`HoldTakenOff`).
