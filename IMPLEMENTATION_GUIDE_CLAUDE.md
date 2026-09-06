# Housecat handoff: implementation and continuation guide

Read `GOAL_CLAUDE.md` first. This guide records the state handed off on 2026-09-07, not a claim that upstream branches will remain unchanged.

## 1. Start in the right checkout

```powershell
Set-Location -LiteralPath B:\housecat\.worktrees\match-plan
git status --short
git log -6 --oneline
gh pr view 19 --repo jethac/housecat --json url,state,isDraft,baseRefName,headRefOid
```

Use this linked worktree for app changes. `B:\housecat` is the original checkout on `milestone-a-headless-core`; do not switch it or overwrite its work. The clean detached checkout at `B:\housecat\.worktrees\shared-stack-clean` is for reproducibility and native builds. Do not run concurrent Cargo jobs sharing `B:\housecat\target`.

Before making new changes, read repository instructions if present. No `AGENTS.md` was found at the two checkout roots during this handoff. Other directories may carry their own instructions.

### Formerly uncommitted work finalized at the user's request

The following files were held separately during UI implementation. The user explicitly requested semantic commits during handoff, so they are now committed as CLI integration, MCP integration and historical records. Preserve their content and inspect the final Git log; do not discard them as unrelated leftovers. Parenthetical untracked markers describe their original state only:

```text
crates\housecat-headless\src\cli\segment.rs
crates\housecat-headless\src\mcp\server.rs
crates\housecat-headless\tests\cli_roundtrip.rs
crates\housecat-headless\tests\cli_segment_edit.rs (untracked)
docs\implementation\MATCH_PROGRESS.md
docs\implementation\B1-service-report.md (untracked)
docs\implementation\A2-foundation-review.diff (untracked)
docs\acceptance\issues-12-16-native-character.md (untracked)
tests\e2e\core-workflow.spec.ts
```

An earlier subset of B1 core service/desktop adapter work was intentionally committed for normal revision-checked native editing. The remaining headless changes above now complete these adapter slices, not all of B1. The archived `A2-foundation-review.diff` is review history, not a patch to apply automatically. The old character acceptance file is only a dated placeholder and makes no validation claim.

Breaking adapter contracts: CLI `segment update-target`, `confirm`, `lock` and `note` require `--expected-revision`. They print `{operation_id, outcome}`; conflict/rejection exits nonzero. `--operation-id` is optional, but automation requiring response-loss replay should supply and retain one. MCP `segment_update` requires both `expected_revision` and `operation_id`, and preserves structured error outcomes. CLI default status remains draft; MCP default remains translated. Invalid status/note types do not silently default. The guide's finalization section records fresh tests and commits.

## 2. Read these records

All paths below are relative to the migration worktree:

1. `docs\superpowers\specs\2026-09-06-shared-ui-stack-design.md`: approved scope and acceptance.
2. `docs\superpowers\plans\2026-09-06-shared-ui-stack.md`: implementation checklist; acceptance boxes intentionally remain open.
3. `docs\acceptance\2026-09-07-shared-ui-native.md`: authoritative chronological native evidence and limits, including final `251c1d3` screenshot.
4. `docs\implementation\NATIVE_SESSION_INTEGRATION.md`: native architecture.
5. `docs\implementation\SHARED_UI_PROGRESS.md`: history and decisions. Earlier entries describe failures later fixed; read through the later entries.

The latest user instruction supersedes old shared-PR status/task notes: **another agent handles the filed shared-library PRs and merges**. Housecat currently consumes `03e947...`; wait for a concrete replacement revision before changing the pin, while continuing independent app work. Shared PR6 was observed merged externally during handoff; PR7/8 were open. Do not spend the handoff rechecking/managing that queue.

## 3. Architecture map and invariants

| Area | Entry points | Invariant |
| --- | --- | --- |
| Workbench | `src\components\workspace\HousecatWorkspace.tsx`, `actions.ts`, `editorToolPanels.tsx` | Shared shell/menu/palette and stable panel registrations; one owned editor instance |
| Native React lifecycle | `src\hooks\useNativeWorkspace.ts`, `src\App.tsx` | Enable by authentication + setup completion, not transient settings loading; close listener exists before start |
| Native domain/session | `src\lib\nativeWorkspace.ts` | Hydrate committed DB state before editable readiness; never replace dirty drafts |
| Native host coordination | Search imports from `nativeWorkspace.ts` into the coordinator/host adapter | Guard release with pending-save flush; acknowledge rendered ownership; preserve failed release |
| Editor authority | `src\lib\editorAuthority.ts`, `editorCommands.ts`, `src\stores\editorStore.ts` | Recheck authority and context at execution/after awaits; route remote commands to the owner |
| Session transport | `src\lib\editorSession.ts` | Transfer selection IDs and committed invalidations, not dirty text; deduplicate intents |
| Logout | `src\lib\sessionCommands.ts`, native hook/runtime, workspace `actions.ts` | Native release precedes auth clearing; missing/stale dispatcher fails closed; secondary logout refuses |
| Tool data | `src\hooks\useEditorWorkspaceData.ts`, tool stores/panels | App-level loading survives editor detachment; ignore stale results and identity-only refreshes |
| Native API wire | `src\lib\api.ts`, `qaWire.ts` | Normalize native QA fields/severity/spans before rendering |
| Theme/common UI | `src\components\AppStyles.tsx`, `src\components\ui`, `src\index.css` | Shared controls/tokens; local UI exports are compatibility paths, not copied implementations |

Registered panels: `housecat.navigation`, `housecat.workspace`, and `housecat.tool.{tm,qa,glossary,mt,notes,chat}`. The workspace panel holds the active domain view. It is not a separate editor per project/tool. Owned inactive tool tabs may stay mounted; unowned panel content must not mount. Generic render-failure isolation is in the shared library.

### Native behavior details worth retaining

- A secondary connects to the same local project/database and hydrates committed rows before readiness acknowledgement. Main and child must not both acquire write authority.
- The interaction freeze covers portal input and keyboard events; recovery controls remain reachable. Settings save must not dispose a live native runtime.
- Initial local hydration (`selection === null`) waits for project loading/transitions and can retry superseded clean reads. Explicit remote/handoff selection IDs stay fixed. Dirty drafts always reject hydration; this is not a write-retry mechanism.
- Periodic/focus refresh is coalesced and drained before transfer. Refresh file lists too; imported files otherwise go missing in another window.
- Normal native draft saves/Confirm use operation IDs plus expected revision. `pendingConfirmation` spans prerequisite save AND confirmation, so flush/close/transfer cannot pass halfway through a confirmation. New typing survives stale acknowledgements.
- Conflicting writes retain the user's draft and expose copy/discard recovery. Do not restore legacy unconditional saves to make a race disappear.
- Logout from main uses the guarded `endSession`; remaining children cause refusal. Secondary logout directs the user to return to main. Failed/disposed dispatcher completion cannot clear authentication.
- `checkAuth` currently auto-authenticates local usage at startup. The observed login screen after logout is not evidence that the product needs a cloud account.

### UI-specific pitfalls already fixed

- Shared Button wraps children. Put icons in `leftIcon`/`rightIcon` where appropriate; complex vertical/card content needs an explicit inner layout. PR8 added support for child-only icons, but a wrapper does not automatically inherit root flex direction.
- Shared button dimensions required extra reserved space in the segment ID cell: `padding: '0 28px'`. Do not reintroduce bookmark/ID overlap. Project opener text uses normal weight so secondary metadata does not inherit button emphasis.
- File-tree flex children need `minWidth: 0`, ellipsis and reserved export-control width. Shift+F10/ContextMenu opens file/folder actions without selecting another row.
- Row heights use per-grid caches and ResizeObserver measurements. Resetting virtual offsets must retain measured heights, or wrapped text overlaps subsequent rows.
- Add Glossary Term is mounted at App scope, not EditorView, so a glossary-only detached window can open it. Session/draft guards prevent old load/save/timer completions resetting newer text.
- Native QA uses fields different from the frontend presentation model. The old `rule_type.replace` call on native data crashed the whole UI after Confirm navigation. Keep API-boundary normalization and warning-only results.
- Remaining raw elements are intentional specialized translation input, autocomplete/match rows, tree/group/session navigation and a native range slider. Do not mechanically replace them just to get a zero raw-tag count.

## 4. Validation commands and evidence

Node requirement in package.json: >=24.15.0. Use the repository's installed dependencies and immutable pins. Full test worker fan-out caused resource-contention timeouts during simultaneous builds; the unmodified suite passed with two workers. Do not inflate timeouts or weaken assertions to hide a regression.

```powershell
Set-Location -LiteralPath B:\housecat\.worktrees\match-plan
npm run typecheck
npm run lint
npm test -- --maxWorkers=2
npm run build
$env:CARGO_TARGET_DIR = 'B:\housecat\target'
cargo check --locked -p housecat
cargo build --locked -p housecat --features custom-protocol
```

Run commands sequentially when their outputs depend on prior success. Close the fixture executable gracefully before overwriting it. The custom-protocol build embeds `dist`, so build the frontend first. Use `npm ci` in a clean consumer checkout when pins/lockfiles change; do not rely on a locally linked shared package. Update package.json/package-lock.json and src-tauri/Cargo.toml/Cargo.lock together.

Known verification at handoff:

- `complete-controls-tests.log`: 360 tests / 58 files pass, with two workers; whole typecheck/lint pass.
- Final style-only follow-up: 4 row/welcome tests pass; clean production/native builds and native spacing screenshot pass at `251c1d3`.
- Earlier revision operation service validation: 14 core integrity tests and 3 desktop adapter tests passed. Locate those tests before modifying CAS logic; this handoff does not claim a fresh full Rust workspace test run.
- npm ci audited 488 packages with zero findings. Production bundle retains a size warning; no comprehensive performance benchmark is claimed.
- Clean build can modify generated `src-tauri\gen\schemas\desktop-schema.json` and `windows-schema.json`. Only restore these if they are confirmed incidental generated changes from your build. Do not blanket restore the tree.

The clean checkout is detached at `251c1d3`, with no tracked changes after generated schemas were restored. Handoff documentation commits do not change the tested app source.

## 5. Real native fixture and safe automation

All native acceptance data is under:

```text
B:\housecat\.worktrees\match-plan\artifacts\native-acceptance
```

This directory is ignored/local and **will not travel with a Git clone**. Preserve it or recreate a dedicated fixture if Claude runs elsewhere. It contains `housecat.db`, isolated `webview`, screenshots, logs, Python helpers and a private pywinauto installation. No personal DB was opened for acceptance.

The fixture app was closed after the final run. `desktop-pid.txt` is stale until the next launch; always validate process/window identity. The executable at `B:\housecat\target\debug\housecat.exe` was built from clean `251c1d3`.

```powershell
Set-Location -LiteralPath B:\housecat\.worktrees\match-plan
& artifacts\native-acceptance\start_fixture.ps1 -Label claude-acceptance
python artifacts\native-acceptance\compact_main.py
python artifacts\native-acceptance\capture_isolated.py
python artifacts\native-acceptance\verify_roundtrip.py
# When finished:
python artifacts\native-acceptance\background_close.py
```

`start_fixture.ps1` sets the isolated WebView folder and launches with `--db` pointing to the fixture database. `compact_main.py` defaults to 1536x1152 physical pixels, which was 1024x768 logical at this machine's 150% scaling. It accepts width/height arguments; 2100x1350 was the wide 1400x900 logical run. Re-measure if DPI changes.

Useful helpers:

- `targeted_input.py click X Y`, `text TEXT`, `key VK`: sends only to the exact fixture main window renderer. Coordinates are physical offsets including the native title bar; inspect a fresh screenshot before acting.
- `capture_isolated.py`: PrintWindow capture of fixture main/child only. Prefer this over desktop screenshots, which were obscured by unrelated apps in earlier attempts.
- `inspect_picker.py`: locates native picker dialogs owned by the fixture PID, records HWND and prints control identities.
- `select_picker.py TITLE EDIT_ID ABSOLUTE_PATH`: verifies the owned picker, sends cross-process edit messages, reads text back, then clicks its accept button. Paths are restricted to the acceptance directory. Folder Edit ID was 1152, Open filename 1148, Save filename 1001; verify rather than assume.
- `background_return.py`: specifically targets the fixture child and clicks Return. Its coordinates are tied to the captured child layout, so inspect before reuse.
- `verify_roundtrip.py`: readonly SQLite and XML assertions for `Native final roundtrip`, exact folder and two reviewed translations.

Do not use old CDP/hidden-state smoke helpers. Do not send blind foreground keyboard input or terminate unrelated Node/Cargo/browser processes. Several other projects were building on this machine. `targeted_zoom.py`, `background_zoom.py` and old guarded zoom attempts did **not** establish 200% native zoom; do not cite them as passing evidence. Some old captures were invalid desktop/occluded images; use the named accepted evidence below.

### Fixture data and accepted artifacts

`Native final roundtrip` uses `artifacts\native-acceptance\roundtrip-project`. `fresh-import.xlf` supplied two units:

| Source | Saved target |
| --- | --- |
| A small garden. | Un petit jardin. |
| Good morning, 日本語. | Bonjour, 日本語. |

Export is `fresh-export.xlf.xliff`: the native format filter appended `.xliff` to the entered filename. Both DB rows are reviewed with revision >=2 and the exported XML matches exactly. Restart reopened both saved translations.

The DB also contains `Native UI acceptance` (older two-row fixture) and `Native roundtrip` (an accidental earlier picker selection imported roughly 460 fixture/cache rows). Those are not personal data, but do not mistake the accidental project for the successful fresh roundtrip. The picker issue was in cross-process automation, not evidence of an application path parser failure.

Key accepted images: `native-import-layout-fixed.png`, `native-fresh-translated.png`, `native-fresh-restarted.png`, `native-final-wide-dark.png`, `native-shared-status-menu.png`, `native-logout-refused.png`, `native-logout-after-return.png`, `native-final-row-spacing.png`. Earlier `native-remote-draft.png`, `native-return-main.png` and `keyboard-palette.png` cover earlier commits. See the acceptance record for attribution. Native stderr showed initialization only in the final run; it is **not** the full WebView console.

## 6. Remaining implementation/acceptance sequence

1. Inspect the current app and unfinished checklist, then exercise native zoom and IME through real user-visible input. If the available automation cannot perform a check, record the exact limitation; do not substitute a smaller browser viewport for a native zoom pass.
2. Capture actual WebView console/CSP diagnostics under the existing policy. Theme injection receives the bootstrap style nonce; the preexisting `style-src` configuration was not relaxed by the migration. Remove temporary diagnostic instrumentation after use.
3. Audit remaining tool flows, narrow panels, focus, failed-save navigation and layout persistence against the spec. Tests exist for many races, but coverage is not a universal native UI certification. Keep results tied to the actual tested revision.
4. Integrate with current Housecat master in a separate clean worktree/branch once the correct foundation/history strategy is established. PR19 currently isolates migration review against `shared-ui-foundation`; retargeting it directly to master would expose unrelated history and conflicts. Preserve master-side fixes and the preexisting B1 work.
5. Consume the shared-library integration revision supplied by the other agent, if/when ready. Regenerate both lockfiles and repeat affected installed-consumer/native validation. Do not manage or merge the filed shared PRs yourself.
6. Update PR19 using an exact body file (`gh pr edit ... --body-file ...`), update the acceptance record and plan, and provide a precise final account of passed checks and limitations. Do not merge without authorization.

## 7. Historical boundaries and housekeeping

- Legacy writers are not globally migrated to CAS. Normal native draft save/confirmation and the newly committed CLI single-edit/MCP update adapters use the shared service. Other bulk/status/lock/voice/propagation paths still require individual assessment. A complete operation-service rewrite is separate scope.
- Optional custom QA-profile wire shapes were not fully migrated; production callers currently omit the profile. Do not claim optional wire compatibility from normalized default results.
- Do not delete caches/worktrees recursively to recover space without checking exact targets. A prior broad cleanup attempt was rejected by automatic review and was not bypassed. There was roughly 35 GB free on B: during the final work; recheck if needed.
- Old Codex goal tracking had a stale blocked status despite resumed productive work. These documents, Git and the acceptance evidence are the handoff authority; do not mark a goal complete merely to repair tool bookkeeping.
- All delegated implementation work was integrated before handoff. No subagent or native build is intentionally left running for Claude. Recheck OS processes before assuming a shared build target is free.
- Handoff files in `B:\housecat` are discovery copies. The matching copies in the migration worktree are the versioned handoff; keep them synchronized if updating this transfer record.

## 8. Final semantic commits and validation

The user's final instruction to commit outstanding work supersedes the earlier decision to leave B1 adapter changes dirty. These semantic commits were created:

| Commit | Scope |
| --- | --- |
| `2e2af26` | MCP revision/operation-ID contract, shared-service routing and structured outcomes, with unit regressions |
| `aae377e` | CLI revision requirements, retry identity and receipt output for target/confirm/lock/note, 5 new CLI contract tests, roundtrip and lifecycle harness updates |
| `fa59d90` | Historical A2/B1 records and fresh adapter verification; dated character placeholder explicitly labeled as lacking evidence |
| Handoff documentation commit (see latest Git log) | This guide and `GOAL_CLAUDE.md` |

Fresh `cargo test --locked -p housecat-headless` passed all 50 tests: 39 unit, 3 roundtrip, 5 CLI edit-contract, 2 voice, 1 MCP stdio. The default feature set includes MCP. `npm run test:e2e` passed its separate isolated CLI lifecycle test against the newly built headless executable. Independent read-only review found no introduced correctness blocker. Existing compiler warnings remain; no full Rust formatting/lint or global B1 completion is claimed.

Logs: `artifacts\native-acceptance\handoff-headless-tests.log` and `handoff-cli-lifecycle.log`. The desktop native binary/visual evidence is still from `251c1d3`; these final changes concern headless adapters and documentation, not a newly tested desktop build. `B:\housecat\target\debug\housecat-headless.exe` was rebuilt for the handoff tests.

The migration worktree should be clean after these commits. The original checkout had preexisting untracked `MATCH_PLAN.md`, `_fixture_search2\` and `docs\`; those belong to its separate branch and were not swept into the migration. Only the two discovery handoff documents are added there. Do not interpret cleanliness of the migration worktree as authorization to clean the original checkout.
