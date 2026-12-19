---
name: spec-driven-development
description: A way of building software against a specification — the spec is the source of truth and only an exact implementation of it is acceptable (features may be deferred, partial or wrong implementations never are), tests come first by default, and when there are no external consumers to protect there is no backward compatibility. Use before designing, implementing, fixing or refactoring anything in a project that implements a standard, protocol, rulebook, RFC or written product spec, when deciding whether a refactor is worth doing, and when changing something for speed.
---

# Spec-driven development

Three commitments, in order of precedence. When they pull against each other,
the earlier one wins.

1. **The spec is the north star.** The specification says what is correct, and
   only an exact implementation of it is acceptable. A feature may wait;
   correctness may not.
2. **Test-driven development.** A behaviour is pinned by a test that failed first.
3. **No backward compatibility** (when nobody outside the repository depends on
   the code). Build the optimal design and refactor to reach it.

Before starting, find out what each of these means in the project at hand:
where its specification lives, how its tests are layered, what its local
verification command is, and whether it has external consumers. A project's own
conventions (CLAUDE.md, ADRs, contributing guide) refine everything below.

## 1. The spec is the north star

The specification — a standard, an RFC, a rulebook, a protocol document, a
written product spec — defines correct behaviour. The code, the existing tests,
earlier design decisions and comments are all claims *about* the spec, and any
of them can be wrong. When they disagree with the spec, the spec wins and the
disagreement is a defect.

- **Read the spec; don't recall it.** Open the document and look the clause up
  before citing it. Recalled clauses drift: quotations that were never in the
  document and section numbers that do not exist are common, and they survive
  review because they sound right. If the project has a tool that checks
  citations exist, run it, but remember it only catches labels that don't
  exist; only reading catches the ones that exist but say something else.
- **Read the source data; don't recall it.** The same goes for any external
  reference the implementation encodes — an upstream API's current docs, a
  registry entry, a data catalogue, published errata. Fetch the authoritative
  version before implementing against it.
- **Cite the leaf.** Reference the most specific clause (`RFC 9110 §15.4.9`,
  not `RFC 9110`), both at the implementation and at the test that
  discriminates it.
- **Make the scope visible.** Every part of the spec is either implemented,
  not yet implemented, or out of scope — and which one should be written down
  somewhere reviewable (a ledger, a coverage table, a conformance matrix), not
  left implicit. Something skipped is declared out of scope with a reason, never
  silently absent. An implemented clause names the test that discriminates it.
  A not-yet clause names its issue.
- **Test a behaviour at the highest layer at which a wrong answer is observable
  to a user, and at that layer only.** If a sequence of legal user actions makes
  the wrong answer visible, it belongs in an end-to-end or acceptance test. If
  not, it is a unit test.
- **Spec tests are the specification; example tests are regression.** A test
  written for one concrete case (one customer's input, one fixture file) never
  counts as coverage for the general clause it happens to exercise.

### Defer features, never correctness

Only the ideal implementation is acceptable. What the project implements, it
implements exactly as the spec says. Leaving out what nobody needs yet is fine.
Implementing a clause imperfectly is not.

- **A feature may wait.** A clause or capability no current use case can reach
  waits until one needs it. It is declared as not-yet, never left silently
  absent.
- **An imperfect implementation is a defect, and it is never deferred.** That
  covers three cases:
  - an input the system accepts but whose meaning it ignores;
  - a clause applied without the qualification that limits it;
  - an implemented clause that answers an edge case wrongly, even when no
    current user reaches that edge.
  If the code implements a clause, it implements all of it. "Nobody combines
  these yet" is no excuse for something that is already half there.
- **Ask whether a user could see a result the spec forbids.** Using only
  supported inputs and the interactions the system already allows, could anyone
  ever observe it? If yes, it is a defect. If reaching it needs a capability
  that isn't built, it is a feature.
- **A defect found in review is fixed, not filed.** If it belongs in the change
  under review, fix it there. If it predates that change, fix it in its own
  change straight away. Defects never become follow-up issues; follow-ups are
  for features, tooling and non-spec work.

## 2. Test-driven development

Default loop: **red → green → refactor.**

1. Write the test that states the behaviour. Run it. **Watch it fail, and check
   it fails for the reason you expect** — a compile error, an import error or a
   missing fixture is not the red you are looking for.
2. Write the least code that makes it pass.
3. Refactor with the test green. See §3 for how far.

For a bug, the first commit-worthy artifact is a test that reproduces it.

### What makes the test good

A green test proves nothing if a wrong implementation would also pass it.

- **Name the nearest wrong answer.** For each spec test, write down the most
  plausible incorrect implementation and what in the test rules it out:

  ```
  # Spec: a 304 response has no body (RFC 9110 §15.4.5)
  # Wrong-answer: a server that strips the body from every 3xx response.
  # Ruled-out-by: the 302 beside it keeps its body.
  ```

- **Break the symmetry of the fixture.** Include a control the behaviour must
  leave alone. Avoid coincidental values (equal sizes, identical fields, a
  default that happens to match the expected result) when those values are
  under test. Use two of whatever is being chosen. Assert the exact quantity,
  not a predicate that many implementations satisfy.
- **Prefer paired tests.** Same setup, one variable changed, opposite outcome.
- **Mutation is the oracle.** Where the language has a mutation-testing tool
  (cargo-mutants, Stryker, mutmut, PIT, …), run it on the code you touched
  before opening a PR and state the result. A surviving mutant is a missing
  test, an argued-equivalent mutant, or code for an out-of-scope clause. It is
  never ignored.

### When test-first is not the default

TDD is how the work is done, not a ritual. Skipping the red step is fine when
there is no behaviour to specify first, and you say so in the PR:

- spikes and throwaway exploration — delete them, or rebuild them test-first
  before they merge;
- layout and visual polish, verified by hand;
- generated code, configuration, docs, and pure mechanical renames and moves
  that the existing suite already pins.

A behaviour change or a bug fix is never on this list.

### Verify locally

Know the project's full local check (formatting, linting, the test suites, any
spec/citation/coverage checks) and run it before every push. Don't assume CI or
a git hook will run it for you; a green local run on the exact commit you push
is the gate.

## 3. No backward compatibility

This section applies when the code has no external consumers to protect — an
application, a monorepo whose components ship together, an internal service
whose callers all live in the same repository. Compatibility layers there add
cost and protect nobody. If the project does have external consumers (a
published library, a public API, a stored format others read), follow its
versioning and deprecation policy instead, and keep everything else here.

- **Aim for the optimal solution.** Design what is right for the spec and the
  code as they should be, not what fits most easily around the code as it is.
- **Refactor when the value justifies it.** A refactor pays for itself when it
  removes a class of defect, makes a clause expressible that was not, deletes
  more than it adds, or makes a measured hot path faster (see *Measure before
  optimizing*). Say what it buys in the PR; for a structural change, record the
  decision (an ADR or the project's equivalent).
- **Replace, don't deprecate.** No shims, no re-exports under old names, no
  `_v2` / `new_` / `legacy_` siblings, no feature flags keeping an old path
  alive, no deprecation annotations, no "kept for compatibility" comments.
  Change every caller in the same PR and delete the old thing.
- **Carry the change through every layer it touches, in the same PR:** core
  logic, wire formats, server, client, UI. An interface and its callers change
  together. A field written and never read, or a variant constructed and never
  matched, is a half-finished change, not a staged one.
- **Persisted data is migrated, not dual-read.** When a stored shape changes,
  migrate it and make the code read only the new shape.
- **Superseded tests and docs go too.** Delete a test that pins the old
  behaviour. Mark a replaced decision record superseded. Don't leave a note that
  the old way still works.

Not being afraid of refactors is not the same as churn. A refactor still needs
green tests before and after, and a reason.

### Measure before optimizing

Speed is a reason only when a benchmark shows it. An optimization argued from
reading the code optimizes for guesses — and, while the implementation is still
growing, for code that hasn't been written yet.

- **Benchmarks are the numbers to quote.** Time the real hot paths on realistic
  fixtures. Figures measured by hand on something smaller than a real workload
  are routinely wrong.
- **Before and after, on one machine.** Benchmark the base branch and your
  change back to back, on the same machine. A PR that claims a speedup, or that
  changes a hot path, quotes that output.
- **Ask the profiler where, not how long.** Use profiling to find which
  functions dominate; instrumented timings are not the numbers to quote.
- **A new hot path gets a benchmark** in the PR that adds it.
- **Not a gate.** Benchmarks are wall-clock and noisy; keep them out of the
  routine check, and repeat a noisy run rather than believe it.

## Build in vertical slices

How work is ordered, within the three commitments above.

- **Start with the first piece that is core, small and novel**: central to the
  problem, buildable quickly, and the part that retires the most uncertainty.
  The riskiest unknown goes first, not last.
- **Integrate vertically.** Each slice goes end to end through every layer it
  needs, test-first (§2), and can be demonstrated working. A working slice
  through the whole stack beats polished layers that don't connect yet. This is
  §3's *carry the change through every layer* applied to ordering.
- **Organise the work into scopes**: independent, demonstrable areas, each one
  done when it works end to end, with the dependencies between them stated.
- **Report progress as what works,** not as what has been touched: what is done
  and pinned by tests, and what is still open.
