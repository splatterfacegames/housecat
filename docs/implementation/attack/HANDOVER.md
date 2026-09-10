# Handover — rival-parity programme, 2026-09-11

Written at integration `4b51f27` on `integration/attack-plan`, for whoever
picks this up next. It assumes you have read `CLAUDE.md` and nothing else.

Read these three first, in order, then come back here:
`ATTACK_PLAN.md` → `docs/rival-parity/README.md` → `COMPLETION.md` (beside
this file). `COMPLETION.md` is the one that tells you what "done" can and
cannot mean.

## 1. The single most important thing to know

**The programme's stated goal cannot be reached, and that is settled, not
pending.**

`docs/rival-parity/ACCEPTANCE.md` says only its Final release audit closes the
goal, and that audit needs every one of the 424 source requirements to have an
independently reviewable outcome. Closing them means measuring HouseCat against
eleven commercial CAT tools with lawful access and named editions.

Asked directly on 2026-09-11, the owner confirmed: **there are no rival
licences, for any of the eleven.** Every requirement needing observed rival
behaviour is `blocked-external` — a legitimate terminal state under
ACCEPTANCE.md, and not closeable by engineering.

So do not chase certification. Do not let a green suite become a claim of
parity. The plan warns against it in its own words: *"do not substitute feature
counts or narrative wins."*

What is still worth doing, and what this programme has actually been doing, is
the engineering: the codebase has real, user-visible defects and the plan is an
excellent map of them.

## 2. Where the tree is

`integration/attack-plan`, **185 commits ahead of `origin/master`**, pushed.

At `4b51f27`: **1325 Rust tests, 844 frontend tests, `tsc --noEmit` clean,
clippy 0 errors.** Waves A and B are complete and the B6 joint gate passes
(`crates/housecat-core/tests/b6_joint_gate.rs`, 11 tests).

**`integration/attack-plan` has not merged to `master` and it is your call
whether it should.** The old rule in CLAUDE.md said it must not merge before
the B6 gate passed. That gate passes now, so the branch is eligible. Nobody has
made that decision because it is a decision, not a task.

## 3. What is in flight right now — read this before you touch anything

Two workers were dispatched and their agents are gone. **Their commits are not
lost; they are on branches.** Neither has been reviewed or merged.

**Both branches are pushed to `origin`**, so they survive even if the worktrees
are deleted. Both worktrees are clean as of this handover.

| Branch | Tip | Worktree | Packet |
|---|---|---|---|
| `attack/l08-04-editable-variants` | `f95d105` (6 commits) | `B:\housecat\.worktrees\c2-l08` | `packets/L08-04.md` |
| `attack/l09-02-segmentation-wiring` | `c437560` (4 commits) | `B:\housecat\.worktrees\c3-l09` | `packets/L09-02.md` |

**Both agents were stopped mid-verification on the owner's instruction.** Each
had written all of its implementation commits and was starting its
Verification block when it was halted, so **neither ran a single gate** and
**neither produced a report**. That is the crucial fact about both branches.

`attack/l08-04-editable-variants` reached its last deliverable — the commits
run schema → PO adapter → variant service → adapters → the headless P0 round
trip, which is the packet's numbered order. It *looks* complete. Its tip
`f95d105` is a **`wip(...)` checkpoint I wrote, not the worker**: a modified
convergence test was left in the worktree.

`attack/l09-02-segmentation-wiring` got through items 1, 2 and 3, and reached
item 4 with the outcome the packet asked for if SRX could not be honestly
implemented: `c437560` is *"refuse SRX, naming the constructs that defeat the
engine"*. Read that commit — a named refusal was an explicitly acceptable
result, and a partial SRX would have been worse than none. Its commit
`14b3c87` is likewise a checkpoint I wrote for item 3, which was uncommitted
when the session ended.

Nothing on either branch has been reviewed or verified by me. Assume nothing.

For either branch:

1. Read the packet. Review the diff against it, **on the diff**, not on a
   summary.
2. Run the packet's Verification block yourself before believing anything.
3. Treat both as untrusted until you have.

Their target dirs are `B:\housecat\target-c2-l08` and
`B:\housecat\target-c3-l09`; delete them if you need the disk.

## 4. How this programme works

Every slice is dispatched from a **committed packet** under
`docs/implementation/attack/packets/`. A lane name alone is not an assignment.
The packet names: the defect in user terms, numbered deliverables, owned files,
**explicitly out-of-scope debt**, invariants, verification commands, and stop
conditions. That last one matters — a worker hitting a stop condition is
supposed to report and halt, not improvise.

The out-of-scope section is not padding. It is how the lane's remaining debt
stays visible after a slice lands and the suite goes green.

Working rules that are load-bearing:

- **Logic lives in `housecat-core`.** Desktop, CLI and MCP are thin and must
  all reach the same service. `b6_joint_gate.rs` has adapter gates that fail if
  a front end stops naming a service — extend them as you add slices.
- **`SCHEMA_SQL` is the single DDL authority**, converged on every open. No
  migration arm, no version bump for DDL. A one-shot *data* step is keyed by
  **shape, not version** — a version-keyed arm never fires, because every
  database in the wild is already at the current version. See
  `adopt_settings_tm_links` in `db/migrations.rs`.
- **Presence is a pair** `(target, target_present)`. Never derive presence from
  text emptiness. An entire wave was spent removing that.
- **Nothing in `housecat-core` may `println!`.** stdout is a protocol.
- **Never `git stash`.** The stack is shared across ~150 worktrees; popping it
  destroys other agents' work. This has already happened once in this
  programme and required `git fsck` to recover.

## 5. Two operational hazards that have already bitten

**Disk.** B: runs at 98-100%. A debug target costs 15-25 GB, so **two
concurrent worker targets is the ceiling** — serialise rather than fanning out.
`debug/incremental` under any target is always safe to delete. Beyond that,
check before deleting: I reclaimed 26 GB from `B:\housecat\target` only after
confirming its mtime was six weeks old and the running `cargo.exe` processes
were my own workers on private targets. Disk hitting zero mid-commit has
already truncated a file in this repo.

**Worktree junctions.** A fresh worker worktree has no `node_modules`, and the
cheap fix is a directory junction into another worktree's. **Removing that
worktree follows the junction and empties the target.** It wiped the
integration worktree's `node_modules` once and produced a wall of phantom
"cannot find module" errors that read exactly like a code fault. Tell workers
to *copy* `dist/` (about 1.1 MB, needed by `tauri::generate_context!`) and to
run a real `npm ci` rather than junctioning.

## 6. What was fixed since Wave B closed

Each was a real defect a translator would hit, and each has tests:

| Slice | Defect closed |
|---|---|
| `e2bc3ec` L02-11 | **Reimport destroyed every translation in the file.** Segments were deleted and reinserted with new UUIDs; `segment_revisions` cascaded, so no copy survived. Not one transaction, not in the ledger. |
| `4ca86e1` L05-04 | A project's glossaries had two authorities, neither canonical. |
| `57c689e` L06-05 | Exported XLIFF was **schema-invalid** (no required `source-language`) and inline codes came back as visible escaped text. |
| `548ab2a` L04-06 | A project's memories had two authorities, so confirm could never resolve a destination and learned nothing. |
| `6981e83` L03-04 | QA reported a **deliberately-empty target as a missing translation**, plus 11 reachable `unwrap` panics. |
| `32bd578` L04-05 | **Confirming a segment wrote nothing to the TM.** The participant had 16 tests and no caller. |
| `3c2f5e9` L05-03 | **Three disagreeing implementations** of glossary term matching; the good one reached only QA. |

The recurring shape, worth internalising before you read any lane: *a correct,
well-tested component that no user can reach.* Most of this work was connecting
things, not building them.

## 7. What is known broken and not yet fixed

Recorded with `file:line` evidence in `waves/C1-survey.md` and
`waves/C3-survey.md`. The ones I would rank highest:

1. **Fuzzy TM silently truncates at 100,000 units** (`tm_engine.rs:261-263`),
   and `get_tus_for_fuzzy` orders by `id` — by **UUID text** — so which units a
   translator can reach is decided by a hash. The lane's own 1m-unit gate is
   incorrect by construction.
2. **No spelling or grammar engine of any kind.** `QaCategory::Spelling` and
   `ProjectSettings.spellcheck_enabled` are inert placeholders; the only real
   spellcheck is the browser's on a textarea.
3. **`block_on_error` / `block_on_warning` gate nothing**, so no QA finding
   blocks any status transition. QA issue overrides live in an in-memory `Map`
   lost on reload, against a gate requiring them "attributed and auditable".
4. **Client TM is neither quarantined nor marked**, though CLAUDE.md claims
   both. `TmSourceType` is never constructed with a value anywhere in Rust, so
   the frontend's "Reference TM" badge is unreachable outside mock data.
5. **No split, merge or resegmentation** of an existing segment — zero
   implementation. **No bitext alignment.** **No client return packages** —
   half of L06's name, with no code at all.
6. Undo reverses **only** the two propagation kinds. A single edit, confirm,
   lock, note, find/replace, pretranslation or import cannot be undone.
7. Blind mutation routes carry no expected revision and do not even bump
   `edit_revision`: `update_segment_target_inner`, `lock_segment`,
   `add_segment_note`, `services/pretranslate.rs:302`.
8. The editor's Ctrl+Z is an in-memory text stack, not a ledger operation.
9. `Database::in_memory()` is `max_size(1)` and the desktop import path
   deadlocks on it — some helper holds a pooled connection across another
   `get()`. Latent: production uses a file-backed pool.
10. `db/tm_repo.rs` maps any unrecognized `tm_type` string to `Reference`, so
    an unknown value silently becomes a memory nothing can write to.

Two witness tests deliberately assert **broken** behaviour so the suite stays
green while the defect cannot be forgotten; each says so and carries
instructions to flip it. See `tests/c2_export_identity.rs` — its third test
still witnesses that DOCX, XLSX and PPTX are importable and unexportable.

## 8. Where the maps are

- `waves/C1-requirements.md`, `C2-`, `C3-`, `C4-`, `C5-`, `C6-` — every routed
  source requirement, quoted.
- `waves/C1-scenarios.md`, `C2-scenarios.md` — the parent acceptance scenarios
  in full. **A slice is finished when its scenario runs end to end**, which
  EXECUTION.md states outright.
- `waves/unrouted-requirements.md` — **54 requirements no lane owns.** They
  need a coordinator decision and stay in the denominator; unresolved
  applicability is not an exclusion.
- `waves/C1-survey.md`, `C3-survey.md` — the code surveys the packets were
  frozen against, cited to `file:line`. Where they contradict a lane summary or
  STATUS.md, the code wins; both surveys corrected stale beliefs.
- `STATUS.md` — the running log. Long and partly historical; the newest
  sections are the current ones.

## 9. If you want a next step

In rough value order, all with packets or surveys already written:

1. Finish and integrate the two in-flight branches (§3).
2. **L07** — DOCX/XLSX/PPTX/ODT/HTML delivery. `waves/C2-scenarios.md` has a
   **P0** here and its own wording names the blocker: "the canonical
   dispatch's absent writers". The witness test already exists.
3. The fuzzy truncation (§7.1) — it is silent, and silence is the problem.
4. C4 (L10 review/LQA), C5 (L12), C6 (L11 native UI, 70 requirements — the
   largest single lane) are unstarted and unsurveyed. Survey first; every
   survey so far has corrected something.
5. Wave D is unstarted. D2 is a greenfield on-premises team service.

Whatever you pick: freeze a packet first, dispatch from the committed packet,
review the return against it **on the actual diff**, and keep the out-of-scope
list honest. That discipline is why the returns in this programme have been
trustworthy — every worker so far reported something inconvenient rather than
hiding it, including one that told me an invariant I had written was badly
worded and it had refused to contort the code to satisfy it.
