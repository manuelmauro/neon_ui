---
type: Architecture Decision Record
title: Measure performance in three layers
description: Pin per-frame work with counts in the tests, time and weigh frames headless in a benches crate, and measure real rendering with a scripted showcase run; only the counts can fail a check.
tags: [performance, testing, workspace]
generated:
  by: arkouda/0.8.0
  at: 2026-12-17T15:16:36Z
status: draft
lifecycle: proposed
deciders: [manuelmauro]
---

# Measure performance in three layers

## Status

Proposed

## Context

The kits run every frame of a game, on phones first. Nothing measured what
they cost: not the time a frame takes, not what it allocates, not how soon
a touch shows. A kit that redraws a settled screen drains a battery. Two
tests pin that a settled skin and a finished fade write nothing more, but
nothing looks at a whole screen.

The questions need different instruments, and one harness can't answer all
of them well:

- *Does a settled screen do no work? Does a drag show in the frame it
  arrives? Does a closed popup leave anything behind?* These have exact
  answers. They are the same on every machine.
- *How long does the kit's share of a frame take, and what does it
  allocate?* Time depends on the machine and what else it is doing.
- *Does the game hold 60 or 120 fps?* That takes a renderer, a GPU and a
  screen, and the kits are built without any (see
  [the shared core](shared-headless-core.md)).

Cargo adds features up across what it builds together, so a benchmark that
turns rendering on must not be built with the kits' own tests.

## Decision

Performance is measured in three layers, each with the instrument that
suits it.

- **Counts, in the tests.** What has an exact answer is a test:
  which components a settled screen changes (none), in which frame an
  input shows, and that entities and assets return to where they were.
  They run in `just test` and fail like any test.
- **Time and memory, headless, in `crates/benches`.** Criterion times
  whole frames (`App::update`) of realistic screens, with layout, text and
  picking but no renderer. A second benchmark counts allocations with its
  own global allocator. The crate turns on no Bevy feature the kits lack,
  so it is a default member: `just ci` lints it and runs its tests, which
  pin that each scenario does what its name says.
- **Real rendering, in the showcase.** `showcase --bench` plays a scripted
  session with vsync off and reports percentiles of the frame time, not an
  average, since an average hides stutter.

All three share the screens in `screens`, and the showcase shows each of
them but the long lists, which are there only to be timed. The apps and the scripted finger the first two
share live in `ui_testkit`, a development-only crate that knows neither kit.

**Only the counts can fail a check.** Times are compared by hand, before
and after a change, on one machine. They stay out of `just ci`.

## Consequences

- A change that makes a settled screen do work fails a test on any
  machine, without a tolerance to tune.
- A claim that something is faster quotes `just bench` on the base and on
  the change, run back to back.
- Headless times leave out extraction, batching and the GPU. They say
  whether the kit got slower, not whether a game holds its frame rate.
- Numbers from a desktop are for comparing changes. Frame-rate targets
  need a run on a mid-range phone, which nothing here automates.
- The showcase's times don't tell the GPU's share apart. Bevy records it
  only on Vulkan and DX12, so on Metal and the web it needs the platform's
  own profiler.
- The time from a touch to the screen lighting up is not measured: it
  includes the touch panel, the compositor and the display, and needs a
  camera. The tests pin only the frames the kit itself adds.
