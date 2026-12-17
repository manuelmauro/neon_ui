---
name: adversarial-pr-review
description: Review a pull request with two independent adversarial reviewer subagents and a validator that reproduces their findings and applies only the ones that hold up. Use when a PR is opened or someone asks for one to be reviewed, and before merging a PR that has not been through it. Covers briefing the reviewers, the validator's accept/reject rules, applying fixes test-first on the PR branch, and verifying with the project's local checks.
---

# Adversarial PR review

Every PR gets **two adversarial reviewers**, then **one validator**. Reviewers
only report. The validator is the only one that turns findings into commits.

Why: one reviewer misses things, and some of its findings are wrong. Two
independent reviewers routinely catch real defects the other missed (tests that
pass against a deliberately naive implementation, code paths only mutation
testing exposes), and both also report findings that don't survive a closer
look. Two reviewers widen coverage; the validator keeps unchecked findings from
being applied as they are.

## Roles

| Role               | Does                                                             | Never                                                     |
|--------------------|------------------------------------------------------------------|-----------------------------------------------------------|
| Orchestrator (you) | Briefs the agents, relays results, answers the user              | Re-runs a review it delegated, or applies findings itself |
| Reviewer A, B      | Read the PR and report ranked findings                           | Edit, commit, push, or comment on the PR                  |
| Validator          | Reproduces each finding, rejects or applies it, verifies, pushes | Applies a finding it could not reproduce                  |

Launch both reviewers in one message so they run concurrently. Launch the
validator when both have reported.

Before briefing anyone, collect what the agents will need from the project:
its conventions (CLAUDE.md, contributing guide, ADRs), its specification if it
has one, its local verification command, and where the PR's branch is checked
out. If the project has a companion skill describing how it is built (for
example `spec-driven-development`), point every agent at it.

## 1. Brief the reviewers

A reviewer knows only its brief, so the brief carries everything it needs.

- **The code, not your conclusion.** Point it at the PR (`gh pr diff <N>`, or
  `git diff origin/<base>...HEAD` in the PR's checkout) and the files it
  touches. Don't hand it your view of what is wrong: a reviewer given a
  hypothesis tends to return it confirmed.
- **Different emphases, free range.** Give each reviewer a different emphasis so
  they don't duplicate each other, and let both report anything they find.
  A split that works well:
  - **A, correctness:** read the specification, docs or upstream references the
    change relies on — the actual text, not memory. Look for wrong behaviour,
    missing edge cases, error paths, concurrency and resource issues, and tests
    a wrong implementation would also pass (no named wrong answer, symmetric
    fixtures, assertions loose enough for many implementations, surviving
    mutants).
  - **B, design and code quality:** types that admit illegal states, guesses
    encoded as facts, missing or misused standard abstractions, dead fallbacks,
    positional boolean flags, visibility, module seams, duplication, and
    half-finished changes across layers (a field written but never read, a
    variant constructed but never handled).
- **Read-only.** Say so explicitly: no edits, commits, pushes, or PR comments.
- **The project's conventions,** so they aren't flagged as defects: list the
  ones that a generic reviewer would otherwise fight (e.g. no backward
  compatibility, test placement, module layout, no optimisation without a
  benchmark, citation style).
- **Verify before reporting.** Every claim is checked against the code: all call
  sites before "this parameter is always set" or "this flag is always false",
  the spec or docs before "the spec says".
- **Report format.** A ranked list, most valuable first, capped (about 15). Each
  item gives `file:line`, the current code, the proposed change, a concrete
  failure scenario or the class of defect it removes, and **clear win** or
  **judgment call**.

## 2. The validator

Give the validator both reports verbatim, the PR number, and the path of the
PR's checkout.

For each finding:

1. **Reproduce it.** Read the code and the relevant spec or docs. For a
   behaviour claim, write the test that would show it. A finding the validator
   cannot reproduce is **rejected**, and the reason is recorded.
2. **Judge it against the project's principles.** The specification wins over
   the code, the tests and the reviewer. The correct design beats the smallest
   diff. A finding that only works around the code as it is, or that contradicts
   a recorded convention (such as adding a compatibility shim in a project that
   forbids them), is rejected.
3. **Merge duplicates.** When both reviewers found the same thing, it is one
   finding, and the more precise of the two descriptions is kept.
4. **Defer only features, never defects.**
   - **A defect gets fixed.** Wrong behaviour, a skipped clause, an input that
     is accepted and then ignored: fix it in this PR when it belongs here. When
     it predates this PR, report it to the orchestrator as a defect that needs
     its own PR now. It never quietly becomes an issue.
   - **Other findings can become issues.** A real finding about a missing
     feature, tooling or unrelated cleanup can become a follow-up issue rather
     than being silently dropped. Ask the orchestrator before opening one.

Applying what survives:

- **Behaviour changes go test-first.** Write the test, watch it fail for the
  reason the finding gives, then fix. A refactor the existing suite already
  pins needs no new test, and the commit says so.
- **Work in the PR's own checkout, on the PR's own branch** — preferably a
  dedicated git worktree, never someone's main working copy.
- **One commit per finding or per tight group of them,** with a message that
  says what the change buys. Follow the project's and user's commit-message
  rules (for example, about attribution trailers).
- **Carry each change through every layer it touches** (core, wire format,
  server, client, UI) in the same commit.
- **If a fix needs a decision record** (ADR) and several agents work in
  parallel, use a number the orchestrator reserved for this PR; parallel agents
  otherwise all grab the same "next" number.
- **Verify with the project's full local check** before pushing — don't rely on
  CI or hooks to catch it. Watch for checks that reformat files in place (the
  tree must be clean afterwards) and for guards that skip untracked files
  (`git add` new files before trusting a green run). Worktrees should not share
  build output directories.
- **Push to the PR branch.**

The validator's report:

| #   | Finding (reviewer) | Verdict  | Commit / reason                           |
|-----|--------------------|----------|-------------------------------------------|
| 1   | … (A)              | applied  | `abc1234`                                 |
| 2   | … (B)              | rejected | the flag is `true` at `src/combat.rs:136` |
| 3   | … (A, B)           | deferred | follow-up: …                              |

It ends with the result of the local check on the pushed head.

## 3. Report to the user

Relay the validator's table, the commits it pushed, and the check result. Say
which findings were rejected and why, and which were deferred. The agents'
reports are not shown to the user, so anything that matters has to be in your
reply.

## Scaling down

When the user asks for a single reviewer on one dimension ("have a subagent
review the error handling"), run just that reviewer with the brief from §1.
Report its findings and don't apply them. Applying a reviewer's findings without
validation is never the default.
