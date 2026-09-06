# Housecat handoff: goal and current position

Prepared 2026-09-07 (Asia/Tokyo). Read `IMPLEMENTATION_GUIDE_CLAUDE.md` next.

## Active goal

Finish Housecat's migration onto `jethac/tools-frontend-stack`, with a rigorous adversarial UI and native-behavior audit. The user authorized a full stack change. The result must be a usable local desktop product with shared workbench infrastructure, compact controls, Cmd/Ctrl+K, and reliable translation editing across native windows.

The migration is implemented and reviewable, but **not fully accepted or integrated into current master**. Do not start over or equate the draft PR with completion.

## User requirements and ownership

- The product itself cannot be in the cloud. Optional cloud translation providers are fine. Keep local Rust services, SQLite data and file workflows.
- Treat the UI critically: oversized icons, wasted space, clipping, inaccessible controls and broken interactions are real defects, not acceptable defaults.
- Housecat must have a Cmd/Ctrl+K command palette. It now uses the shared palette and action catalog.
- Reusable changes belong in the shared library and require shared-repository PRs; do not copy generic infrastructure into Housecat.
- **Latest user instruction: another agent is handling the already-filed shared-library PRs and their merges. Do not take over that work, re-review those PRs as a new assignment, or wait on them before doing independent Housecat work.** Coordinate only for the immutable revision to consume when their integration is ready. New reusable defects should still be reported/filed upstream.
- Use Windows backslashes for filesystem operations and saved paths.
- Preserve existing unrelated work. Feature-branch commits, pushes and draft PRs have been authorized. This task has not been authorized to merge Housecat's PR.
- The earlier pause was superseded by “keep going.” This handoff request transfers the remaining work to Claude; it is not a request for more Codex implementation.
- The user subsequently requested **semantic commits for outstanding work**. The previously preserved CLI/MCP edits and historical records are now committed separately for this handoff; do not assume they remain uncommitted.

## Where we are

| Item | State |
| --- | --- |
| Working tree | `B:\housecat\.worktrees\match-plan`, branch `match-plan` |
| Last UI implementation commit | `251c1d33d98dba96f48898f99896db0fe87dcb15` |
| Last pre-handoff documentation commit | `43826ae9aa45b60ce7728438612e42829cc25cd3` |
| Handoff adapter commits | MCP `2e2af26`; CLI `aae377e`; records `fa59d90` |
| Housecat review | Draft PR https://github.com/jethac/housecat/pull/19 |
| PR base | `shared-ui-foundation` at `9b47da4`, the actual pre-migration foundation |
| Shared npm and Rust revision | `03e947421f5f863dca22aec7ee77b8f0e296d1a8` |
| Clean build checkout | `B:\housecat\.worktrees\shared-stack-clean`, detached at `251c1d3` |

The original directory `B:\housecat` is on **another branch**, `milestone-a-headless-core`. It is not the migration checkout. Handoff files are copied there for discovery; do application work in the migration worktree.

Remote master diverged substantially from this foundation. At handoff, local `origin/master` was `495bbfaf81c15d333cead6c1e86f5ce131bae2a6`; `origin/master...43826ae` had 259 commits on master's side and 69 on this branch's side. PR19 deliberately compares against the foundation so the migration is reviewable. It is not a master integration or a merge-ready release claim.

## Completed work to retain

- Shared React 19 shell, palette, menus, settings, theme, docking and Tauri host; matching immutable JS/Rust pins and lockfiles. MUI, Emotion, Heroicons and superseded generic UI infrastructure removed.
- Shared controls throughout the editor, project views, tools, dialogs, setup and welcome. Specialized translation inputs, tree/navigation rows and native range behavior remain intentionally app-owned.
- Native ownership coordination, one editor authority, committed-data synchronization, routed editor commands, safe detach/return/close and guarded logout.
- Revision-checked normal native saves and confirmations, serialized confirmation/flush, draft-preserving failures and conflict recovery.
- Actual native audit fixes: QA wire mismatch crash after confirmation, wrapped-row overlap, import-card clipping, blank child icons, sidebar overflow, bookmark/ID overlap, stale dialog completions and initial import/hydration races.
- Dependency patches: the clean install reported zero npm audit findings.

## Evidence already obtained

- Full frontend run: **360 tests across 58 files passed with two workers**; TypeScript and lint passed. Four focused row/welcome tests passed after the final two-line spacing/typography change.
- Handoff finalization: **50 headless tests passed**, plus the separate native CLI lifecycle test, after reviewing and committing the outstanding CLI/MCP adapters.
- Clean consumer install and production/native builds passed. Final code `251c1d3` was built from the clean checkout and visually checked in Windows WebView.
- Native fixture create/import/edit/confirm/export/restart passed, with exact Windows project path, two reviewed revision-checked translations and Japanese text matching exported XML.
- Light/Dark persistence, compact 1024x768 and wide 1400x900 logical layouts, shared status-menu Escape/focus restoration, and final row/icon spacing were checked.
- Native detach/return passed. Main logout was refused while a child owned the editor, preserved both windows, and succeeded after return. Earlier runs verified remote command routing and refused main OS close with children.

Evidence is commit-specific. Read the acceptance record before claiming a behavior was retested on the final code.

## Remaining work, in order

1. Continue Housecat acceptance: native 200% zoom, actual IME composition, comprehensive WebView console/CSP inspection, and any remaining tool/layout/failure scenarios in the spec. Fix concrete findings, with upstream coordination for reusable defects.
2. Determine and execute a reviewable integration strategy for the diverged Housecat foundation versus current master. Inspect actual history and preserve both sides' fixes. Do not blindly reset, rebase a dirty tree, or merge PR19.
3. When the other agent supplies the integrated shared-library revision, update Housecat's JS and Rust pins together, regenerate both lockfiles and validate the installed consumer. Do not independently manage the shared PR queue.
4. Update evidence, plan and PR description to the actual final state. Keep PR19 draft until its acceptance/integration limitations are resolved or explicitly accepted by the user.

Global CAS coverage, a full backend rewrite, and optional custom QA-profile wire support are **not completed** by this UI migration. The handoff also commits CLI update/confirm/lock/note and MCP segment-update routing through the shared edit service. Other legacy bulk/status/lock/voice writers remain a documented correctness boundary. Do not silently claim they are protected by the normal editor CAS path.

## Earlier competitive objective

The user originally requested rival-by-rival delegated comparisons and `MATCH_PLAN.md` to match/exceed relevant rivals. That work remains preserved. The approved shared-stack spec explicitly made this migration the active objective instead of executing the competitive plan. Finish this handoff's active scope first; do not discard the competitive plan or claim all rival metrics have been achieved.

## Definition of done

Shared infrastructure is consumed rather than copied; local translation behavior remains intact; the required native acceptance is evidenced; remaining bugs and integration conflicts are resolved or explicitly accepted; dependency pins/lockfiles are reproducible; unrelated work is preserved; and Housecat's PR accurately represents the resulting code and limits. No completion claim based solely on a green install, unit tests or a shell screenshot.
