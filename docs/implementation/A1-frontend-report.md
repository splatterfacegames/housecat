# A1 frontend verification report

**Status:** Frontend and native-core CLI portions complete. Desktop-native UI smoke and CI runner execution remain separate A1 gates.

## Baseline reproduced

The initial clean install completed, but the repository had no `test` script or declared Vitest/Testing Library dependencies.

- `npm test -- --run` exited 1 with `Missing script: "test"`.
- `npm run typecheck` and `npm run build` each exited 1 with nine diagnostics: missing `vitest`/Testing Library declarations, missing `segmentStatus` and `gitStore` modules, and a stale `refreshStats` call.
- `npm run lint` exited 0.

After test dependencies were installed, the test runner exposed the underlying failures rather than only compiler errors: the segment helper and progress refresh implementation were absent, confirm navigation did not honor the next-untranslated setting, empty targets were sent using the backend-invalid `initial` status, and the welcome test used ambiguous queries. The Git test targeted a Zustand store that the current UI no longer consumes.

## Changes

- Added Vitest 3.2.4, jsdom 26.1.0, and Testing Library React 16.3.0 with `test`, `test:watch`, and `test:e2e` scripts. The standard suite uses jsdom and excludes native E2E tests; the E2E config uses the Node environment.
- Extended TypeScript and ESLint gates to include `tests/e2e`. The typecheck script checks both browser and Node/Vite configurations, and `vite.config.ts` uses Vitest's typed `defineConfig` so its `test` block is valid under `tsconfig.node.json`.
- Aligned frontend segment statuses with the Rust `SegmentStatus` enum. `untranslated` is now a derived filter based on empty target text, while cleared targets are stored as `draft`. Removed impossible `initial` and `locked` stored-status choices; locking remains the existing independent boolean.
- Restored project-stat refresh and scheduled it after real editor save/confirm mutations. The refresh now calls `calculate_project_stats` and maps its live segment counts instead of rereading the stale `projects.stats` snapshot. Confirm navigation now honors `go_to_next_untranslated_after_confirm` and identifies untranslated rows from target content.
- Reconciled the stale Git-store test with the active `ChangesPanel`: the acceptance renders a working change, performs Commit All, verifies the real checkpoint boundary receives the project path/message, and observes the refreshed empty state. No unused Git store was added.
- Repaired the welcome test's ambiguous text/role queries while retaining its onboarding action coverage.
- Added a top-level first-run regression that drives English/French selection and Get Started through the real App and Zustand stores, then verifies the project welcome screen, header, and status bar render. This passes, so the uncertain native UI Automation observation did not reproduce at the React render boundary; no speculative UI change was made.
- Added a Tauri API contract test that verifies project progress refresh invokes the live calculation command and maps its detailed response.
- Assigned Ctrl/Cmd+Enter confirmation to `TargetEditor` instead of also handling it in the bubbling window shortcut listener. Global shortcuts now ignore already-handled and IME-composition events, and ignore all events originating inside a modal so save/navigation commands cannot mutate the background editor. Autocomplete likewise ignores handled/composing events and does not treat modified Enter or Tab as suggestion acceptance. The local Ctrl+Shift+Down condition now precedes plain Ctrl+Down so it skips translated rows as documented.
- Completed the import lifecycle in the project store: after a successful import, it refreshes the file list, selects the exact file identified by `ImportResult.file_id`, and awaits live project-stat refresh. Completion is guarded by project identity so a slow import cannot select a file into a different project after the user switches projects. The resulting `currentFile` transition activates EditorView's existing segment-load effect.
- Extracted the sidebar file-tree model and classified Windows extended, drive, UNC, and POSIX absolute locators as external sources. They render as basename leaves under `External files`, retain the full unchanged locator as a tooltip, and remain keyed by file ID so duplicate basenames are distinct. Genuine relative folder trees and folder-level file operations remain intact.
- Replaced user-facing reads of the persisted `projects.stats` JSON snapshot with a shared core aggregation over current segments. Project lists use one segment scan for all projects; individual desktop, CLI, and MCP project/stat reads request a live summary while internal metadata-only lookups remain cheap. The shared calculation follows the detailed-stat semantics already used by the desktop: a trimmed nonempty target is translated, approved segments also count as reviewed, source words use the CJK-aware core `word_count`, and source characters include all characters.
- Added `tests/e2e/core-workflow.spec.ts`. It launches the real `housecat-headless` executable for every operation, always passes an explicit temporary `--db`, and verifies create → XLIFF import → target edit → fresh-process read → XLIFF export. Each child has a 30-second timeout, and the temporary project/database are removed after the run.

## Verification

All commands ran from `B:\housecat\.worktrees\match-plan`.

| Command | Result |
| --- | --- |
| `npm ci` | PASS; 539 packages installed from the updated lockfile. npm reported 19 audit findings (1 low, 4 moderate, 13 high, 1 critical); dependency-audit remediation was outside this focused repair. |
| `npm test -- --run --reporter=default --reporter=junit --outputFile=artifacts/frontend-tests.xml` | PASS; 7 files, 10 tests, 0 failures; JUnit report written. |
| `npm run typecheck` | PASS; browser and `tsconfig.node.json` projects, 0 diagnostics. |
| `npm run lint` | PASS; `src` and `tests/e2e` checked. |
| `$env:HOUSECAT_HEADLESS_BIN='B:\housecat\target\debug\housecat-headless.exe'; npm run test:e2e` | PASS; 1 native-core workflow test, 0 failures. |
| `npm run build` | PASS; 1,173 modules transformed and `dist` produced. Vite reported existing chunk-size and mixed static/dynamic-import warnings. |
| `$env:CARGO_TARGET_DIR='B:/housecat/target'; cargo test -p housecat-core project_reads_recalculate_stats_from_segments_after_reopen` | PASS; 1 regression passed, 0 failed. The file-backed test reopens the database and checks both project-get and project-list summaries against two current segments. |
| `$env:CARGO_TARGET_DIR='B:/housecat/target'; cargo check -p housecat-headless -p housecat` | PASS; desktop and headless CLI/MCP consumers compile. Existing dead-code warnings remain. |

The later keyboard/IME adversarial pass first reproduced duplicate confirmation (two calls), composition acceptance, modal-to-background save/navigation, and incorrect Ctrl+Shift+Down routing in focused red tests. After the repair, `npx vitest run src/components/editor/TargetEditor.keyboard.test.tsx --reporter=verbose --pool=threads --maxWorkers=1 --testTimeout=5000` passed all seven interaction tests. Coverage includes single confirmation with autocomplete open, composition-safe confirmation and Enter/Tab autocomplete, modal-input isolation, and skipping a translated row to reach the next empty target. Scoped ESLint and `git diff --check` also passed. No frontend build was run during this follow-up because the parent workstream was diagnosing the native bundle separately.

The native import follow-up reproduced `currentFile` remaining null after a successful two-segment import. After repair, the combined focused run of file-tree, project-store, and keyboard tests passed 12/12, `npm run typecheck` passed both TypeScript projects, and scoped ESLint passed. The path matrix covers Windows verbatim/extended, drive-rooted, UNC, and POSIX absolute inputs plus a genuine relative hierarchy and duplicate external basenames. No build was run.

The restart-stat regression begins with the zero-valued persisted project JSON, inserts one reviewed translation plus one approved segment whose target is whitespace, drops the database pool, and reopens the file. Both live get and list return 2 total, 1 translated, 2 reviewed, 1 approved, 1 locked, 7 source words, 2 translated source words, 16 source characters, and 50% progress. No full workspace test or native build was run in this follow-up.

## Remaining gates

- The E2E result is native-core CLI evidence, not desktop GUI evidence. The desktop create/import/edit/restart/export flow still requires the separate native UI harness with its explicit fixture database.
- Imported files outside a project are still persisted as absolute source locators by the Tauri, headless CLI, and MCP import paths. The sidebar now presents these safely without changing reimport/save semantics. A future custody/schema change must separate source location from project-relative display/managed storage consistently across all three backends; stripping only the Windows `\\?\` prefix would leave the underlying absolute-path contract unresolved.
- CI success cannot be claimed until the updated pipeline runs on a GitLab runner. This report only verifies that the exact frontend CI test invocation works locally and emits its artifact.
- This work did not modify `.gitlab-ci.yml` or `RELEASING.md`; those files are owned by the parent A1 workstream.
