# MATCH_PLAN execution ledger

Active worktree: `B:/housecat/.worktrees/match-plan`, branch `match-plan`.
Base: `890bdbee73ef7ddee5060cc2e3d8de1b802e75c5`. Started 2026-09-06.

The previous goal turn made progress by producing and checking MATCH_PLAN.md.
This execution starts from the current source, not historical completion labels.
No plan phase is complete yet.

| Task | Status | Evidence / next action |
|---|---|---|
| A1 | in progress | Frontend implementation delegated; parent updates workspace CI/release gates and runs workspace baseline. Native smoke and actual CI execution remain unverified. |
| A2 | in progress | Parent builds complete rival/metric ledger and fail-closed evidence tools. Licensed comparative trials remain unverified. |
| B1–H4 | pending | Original dependencies and full scope remain in MATCH_PLAN.md. |

Ruling: use the isolated worktree requested by the execution plan, with the plan
and comparison documents copied from the original checkout. Original project
source remains untouched. Git's local exclude prevents nesting this worktree in
future commits.

Ruling: A1 and A2 can progress together because their owned files and interfaces
are independent. One agent owns frontend/package/test files; parent owns CI,
release documentation and benchmark tooling. No schema/operation changes start
until the baseline work has been reviewed.

Ruling: verification configuration cannot certify a release. Missing native
runtime, runner, rival installation or benchmark evidence remains unverified,
while independent authorized implementation continues.

## Continuation evidence, 2026-09-06

Previous goal turn was no progress toward implementation (it inspected and reported
the existing plan). This turn resumed the authoritative worktree and completed
review corrections with new execution evidence.

- Workspace test log `artifacts/rust-workspace.log`: 391 passed, zero failed.
- Desktop build session 4393 finished successfully; fixture launch used explicit
  `--db artifacts/native-smoke/housecat.db` via an absolute argument.
- First-run wizard was observed through native accessibility. After completion,
  the root exposed only empty groups. Screenshot capture was obscured by another
  window; native workflow acceptance remains unresolved, under investigation.
- A1 independent review found stale project statistics and an omitted Node/Vite
  TypeScript check. Frontend owner is repairing both and investigating startup.
- A2 reviewed corrections: durable capability identity, per-sample input drift
  checks, child executable/package provenance, and separate fail-closed
  certification. Registry retains all 196 requirements as unverified.
- Actual benchmark manifest run
  `20260906T091320Z-facc7bde9b14` passed 21 tooling tests. The preceding failed run
  is retained; Windows case-insensitive executable identity caused its test failure.

A1 and A2 remain partial. Next: resolve native UI/review findings, complete local
desktop lifecycle evidence, then continue the full plan's integrity and benchmark
deliverables. No rival comparison or release certification is claimed.

Reviewed A2 foundation committed locally as `d660260`. A1 follow-up now passes
10 frontend tests, browser+Node TypeScript checks, lint and production build;
live progress uses calculated segment statistics. The actual React setup-to-main
regression passes, so no speculative startup fix was introduced. Native restart
still exposed empty accessible groups; parent closed only the fixture application.
Desktop rebuild against latest dist finished successfully (session 35265, exit 0).
A1 independent reviewer is checking the follow-up. Added a CI benchmark-tooling
job retaining manifest-run artifacts; external CI execution remains unverified.

## Adversarial UI continuation

User explicitly prioritized the UI audit and Cmd/Ctrl+K palette. These E1/E3
corrections are progressing alongside A1; their independent display/interaction
fixes do not waive B1–B6 integrity dependencies or certify full E1/E3.
See `UI-native-evidence.md`, `UI-adversarial-audit.md` and
`UI-interaction-review.md` for direct evidence, review and remaining issues.

- Root cause proven: generated desktop CSP nonce blocked Emotion styles. Native
  search icon changed from 388px to 18px after the nonce integration; illustration
  from 1102.67px to 64px. Generated style nonce matches current policy.
- Cmd/Ctrl+K palette implemented and opened in real Tauri WebView; New project
  command opened the real form. Header removes inert Apps/Notifications and Help
  opens keyboard help. Full command registry/remapping remains E1 work.
- Consolidated focused UI tests: 34 passed across 6 files (log in artifacts).
- Actual Settings/NewProject/Import/Export dialogs now use shared Modal; native
  acceptance of the latest versions still pending.
- Reviewed keyboard/IME fixes include exactly-once confirmation, correct shifted
  navigation and blocking editor shortcuts from marked dialogs.
- Native import exposed stale empty editor/stats and external-path tree problems.
  a1_frontend is fixing import completion and external file presentation.
- ui_adversarial_audit owns responsive workbench/grid/right-tool sheet correction
  and the optional shared Modal right-placement extension. No full build yet.

Latest source review resolves the statistics-triggered draft loss and filtered-empty
draft loss. Four regressions cover draft retention and correct identity switching.
The consolidated frontend run now passes 59 tests across 17 files, with TypeScript
and lint passing. Production and normal native builds pass. The final toolbar flex
correction also passes scoped lint and another production build.

The intermediate native fixture completed create/import/edit/restart/export;
the exported two-unit XLIFF retains the saved French target. See the parsed receipt
and scope limits in `UI-native-evidence.md`. The live-stat repository restart test
and three project repository tests pass; desktop/headless Cargo check passes.

Diagnostic WebView port is 9237 with dedicated profile
`artifacts/native-smoke/webview-cdp`. Normal build must replace the diagnostic
binary before release. A1/E1/E3 remain partial pending broader native acceptance.
B1's concrete transaction and draft-recovery brief is ready in `B1-brief.md`.

Rebuilt native acceptance verified dashboard counts after restart, external-file
grouping, target textarea heights of 153px/136px at real 1400×900/1024×768 window
sizes, explicit compact tool drawer, empty-search recovery, and Cmd+K → Settings.
A final toolbar sizing correction was previewed in the live window and included
in the subsequent normal build. The diagnostic process was closed and the normal
binary restored. Full workspace regression execution passed: 392 tests, zero
failures (`artifacts/rust-workspace-final.log`, terminal exit 0).

## B1 transaction foundation

The prior continuation made progress through commit `617a845` and native UI
acceptance evidence. B1 now starts from the reviewed implementation brief.

Two new regressions first failed against the existing connection behavior:
file-backed pooled connections used `synchronous=NORMAL`, and a deferred
transaction allowed a competing writer before its first snapshot read. Logs:
`artifacts/b1-durability-red.log` and `artifacts/b1-transaction-red.log`.

File connections now use `synchronous=FULL`. `Database::transaction` passes an
explicit transaction and uses `BEGIN IMMEDIATE`, reserving the writer before
service reads. The regression verifies a competing writer receives SQLITE_BUSY,
an injected later SQL failure rolls back the earlier write, and the writer lock
is released afterward. All four connection tests pass in
`artifacts/b1-connection-green.log` (terminal exit 0).

This is a transaction primitive, not completed operation integrity. Existing
segment mutation paths still need the shared edit service, revision checks,
idempotent receipts and recoverable draft state. Schema v6 and its migration
regressions are the next coordinated work; B1 remains incomplete.

Schema v6 now adds operation receipts/change snapshots, draft generations,
segment revision tokens and unique history versions. Existing history is never
renumbered or deleted to force migration success. Migration tests first failed
on missing v6, then passed 12/12. The extended public-migrate failure test passed
1/1 and reopens the retained pre-v6 backup to compare duplicate legacy history.
V6 DDL runs only through migrations, preserving non-mutating startup schema
replay before validation. Direct Database constructors must run migrations before
using operation APIs; production init_database already does so.

Editor regressions reproduced failed-save navigation/confirmation, overlapping
saves, typing during confirmation, history navigation failures, reverting to the
old base while a write is pending, late confirmation after a newer successful
save, and filter-induced destination shifts. Fourteen editor/navigation tests pass after
pending-write guards, save coalescing, generation checks and destination
revalidation, including bookmark IDs retained through filter changes. Full
frontend verification passed 68 tests across 17 files, typecheck, lint and build.
The subsequent bookmark correction passed all 14 affected tests, expanded
typecheck, scoped lint and another production build (terminal exit 0). These
changes retain drafts in memory; durable journal and shared edit-service adapter
integration remain required. The operation service is under development in
parallel with this reviewed schema/editor foundation.

The B1 segment-read regression first returned no revision in serialized get/list
results, then passed after exposing the persisted `edit_revision` as `revision`.
Old unmigrated read-only fixtures explicitly read revision zero; malformed present
values propagate errors. Core library checks passed 334/334, including the new
read regression. Frontend Segment now requires a revision and fixture contracts
are reconciled; expanded frontend typecheck passes. The CLI lifecycle harness is updated to submit the
read token and check its increment after restart; execution awaits CLI integration.

Initial operation-service tests passed 11/11, but independent review found unsafe
draft acknowledgement for status/no-op patches and misleading legacy provenance
on human corrections retaining MT metadata. Those findings must be corrected and
retested before the service is accepted. CLI single-edit integration and its
adversarial contract tests are in progress; desktop/MCP and durable draft UI
integration remain outstanding. No B1 completion claim is made.

Read-token exposure committed as `9b47da4`. The updated CLI lifecycle harness
passed against the new CLI executable: create/import/edit/fresh-process read/export,
including required expected revision and persisted revision increment. Log:
`artifacts/b1-cli-lifecycle.log`; 1 test passed, terminal exit 0. Executable SHA-256:
`83833306F615F4111C954C2F9E718EE250906AE71AC54E9C6FDA0A11632FC0A2`.
This is a plain XLIFF lifecycle check of the intermediate CLI build, not acceptance
of the later service acknowledgement fixes or cross-surface certification.

Independent rereview cleared the acknowledgement/provenance fixes after both
regressions failed against the old behavior and the restored operation suite
passed 12/12. A further CLI review found that note retries construct a fresh
UUID/time and notes array, changing the canonical request for the same operation
ID. This requires a shared append-note intent generated inside the transaction;
core and CLI owners are implementing it with retry regressions. Service/CLI
integration remains uncommitted pending that correction and final checks.

### 2026-09-07 handoff finalization

The user requested semantic commits for the outstanding work. The shared append-note correction was already in the core service; the remaining CLI update/confirm/lock/note and MCP segment-update adapters now route through it. Both require caller-observed revisions; MCP also requires an operation UUID, while CLI can generate and print one. The result envelope is `{operation_id, outcome}`; conflicts/rejections are failures, not silent overwrites. Invalid status/note values no longer silently default.

Fresh `cargo test --locked -p housecat-headless` passed all 50 tests (39 unit, 3 CLI roundtrip, 5 CLI edit-contract, 2 voice, 1 MCP stdio). `npm run test:e2e`, using the freshly built headless binary through `CARGO_TARGET_DIR=B:\housecat\target`, passed its isolated create/import/edit/reopen/export test. Logs are `artifacts\native-acceptance\handoff-headless-tests.log` and `handoff-cli-lifecycle.log`. Independent read-only review found no introduced correctness blocker. Global batch/voice writer migration and durable draft recovery remain incomplete; this is not B1 completion.
