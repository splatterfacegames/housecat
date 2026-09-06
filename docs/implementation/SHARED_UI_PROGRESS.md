# Shared UI migration progress

Active objective: retarget HouseCat to `jethac/tools-frontend-stack` with full
stack changes authorized. Earlier MATCH_PLAN/B1 work remains preserved.

Worktree: `B:\housecat\.worktrees\match-plan`, branch `match-plan`.

## Published reusable work

[Shared library PR #1](https://github.com/jethac/tools-frontend-stack/pull/1)
is open and was mergeable when checked. Commit
`45514a7b6c42a24f0ff59439c91c47bc7afb05be` on `housecat-ui-adoption` adds shared
controls, dialogs, notifications, root theme/CSP nonce support, settings
extension sections and guarded/focused-shell launcher behavior. Independent
review fixes are included. Library UI suite passed 101 tests; subsequent toast
corrections passed all 12 toast tests (five new cases), plus typecheck and build.
Library worktree: `B:\housecat\.worktrees\shared-ui-library`.

## Consumer state

HouseCat installs that immutable PR commit with React/DOM 19.2.8 and Lucide1.41.0.
App renders shared WorkspaceShell and one shared action catalog for menus/palette.
Stable navigation/workspace panels preserve a single editor host. Welcome has
no empty navigation dock. Layout preferences are project-scoped. Navigation
actions await save and retain failed drafts. Old Header/palette implementation
and tests were removed after equivalent shared integration coverage.

Fifty component icon migrations replace MUI/Heroicons; explicit size, style,
non-shrinking bounds and filled bookmark/star states were retained. MUI/Emotion/
Heroicons dependencies are removed. Local generic UI import paths now re-export
the shared implementations. AppStyles consumes shared ThemeProvider and
ToastProvider; shell/provider receive the native bootstrap nonce. Shared theme
tokens replace the old neutral/semantic palette through HouseCat aliases.

Pinned consumer checks passed typecheck and 17 focused tests: first-run setup,
shared actions/palette/layout errors, existing modal focus regressions, and
nonce-bearing theme styles. Logs: `artifacts\shared-ui-consumer-typecheck.log`
and `artifacts\shared-ui-consumer-tests.log`. Full frontend tests and lint are
running; final build/native rendering have not yet been checked. Settings
migration is active with shared_settings_extension; its work is not yet verified.

## Remaining required work

- Finish ordinary/shared settings registration while preserving language,
  backup and provider/credential domain editors.
- Migrate editor tools to actual dock panel registrations; preserve one writable
  editor, pending saves and normal Space/IME behavior.
- Add upstream main-session release API: current host cannot switch projects
  after bootstrap because dispose only stops polling. Refuse release with
  secondary windows/pending transfers, preserve recovery and invalidate identity.
- Guard project transitions and native transfers with draft flushing; mount
  editor only under current host ownership. Shared DockWorkspace currently
  retains hidden source content after ownership loss, leaving save timers alive.
- Add host plugin, capabilities, frontend adapter and committed-state refresh
  that never resets dirty text via loadSegments. Keep one writable editor owner.
- Clean install, full checks, actual native CSP/light-dark/compact/zoom/layout/
  menu/palette/settings verification and create/import/edit/restart/export.

## Latest verification and follow-up PR

Final consumer checks pass: 76 tests across 20 files, expanded typecheck, lint,
and production build. The drawer test now checks shared placement rather than
the removed inline-style implementation. Theme-preview regressions reproduce
both system-theme direction changes and pass with explicit preview state.
Provider credentials use independent timers/serial writes, retain drafts across
settings sections, flush on exit, and block closure with visible retry on failure.

Browser inspection used an agent-created local demo tab: shared shell and menu,
palette-to-Settings, dark preview and Cancel restoration were exercised. At
1024x768 the editor had no document horizontal overflow and maximum visible SVG
width was 22px. Responsive tool dock became a compact rail; target text area
measured about 694x138px. These are browser DOM/screenshots, not native acceptance.
Temporary browser viewport override was reset. Vite dev server session99831
serves 127.0.0.1:1420; retain/recheck its handle before reuse.

[Shared library PR #2](https://github.com/jethac/tools-frontend-stack/pull/2)
adds authenticated main-session release, stacked on PR1. Commit
`b1e66791acf3a33dd64a2e7b1e11badd9760ff79`, worktree
`B:\housecat\.worktrees\shared-ui-host`, branch `housecat-session-release`.
Rust13 and host19 tests passed, final browser/session18 passed, with real recovery
write failure/retry and independent review. Cargo is free. HouseCat remains
pinned to PR1 until the native host integration consumes PR2.

No migration completion claim. Reusable changes must be filed as shared-library
PRs per the user's explicit instruction; HouseCat domain behavior stays here.

## Host integration continuation

Committed the verified UI foundation as `17bf42f` without the unrelated pending
B1 core/CLI/MCP edits. The shared-library ownership fix is published in PR #2 at
`00e4dd56125a61e47f0035135cb1d624994d5319`: transferred content and toolbar
components unmount, including their effects, while owned inactive tabs preserve
state. Three regression failures were observed before the fix; all 24 docking
tests, typecheck and diff checks passed. Independent lifecycle review cleared it.

HouseCat now registers the native plugin and a main/host-* exchange capability.
The initial Rust check against b1e6679 passed. npm and Cargo are being repinned
to 00e4dd5 for the ownership fix; installation session18389 and Rust check97295
must be polled to terminal before relying on them. No frontend host session is
connected yet, and the default domain capability still applies only to main.

Native fixtures can use the existing `--db PATH` startup option; startup.rs
rejects malformed options rather than falling back to the personal database.
Project transition guards are in progress in projectStore and its tests with
agent project_transition_guards. ProjectSettingsView no longer unconditionally
closes a project after a failed deletion.

Remaining: finish transition/session coordination, split tool dock registrations,
connect host with authoritative secondary identity, freeze/flush on transfers and
close, committed-state synchronization, and full native/fresh-install acceptance.

Disk exhaustion interrupted verification; automatic policy rejected compiler-cache
removal. B: later had about 35GiB free, so work resumed without that deletion.
Install18389 and Cargo check72183 completed successfully at shared revision
00e4dd56125a61e47f0035135cb1d624994d5319. The earlier check97295 did not start
because of ENOSPC despite the shell returning zero; do not cite it as passing.

Project store now serializes transitions, flushes drafts, rejects newer dirty
text, and offers registerBeforeProjectTransition with kind/from/to context.
Open fetches the destination before releasing the current session. An explicit
isTransitioning state freezes the workbench without unmounting draft content and
blocks keyboard launchers. Failed create/delete after release still requires
future host-adapter recovery. Stale project/file/stats responses are guarded;
generic loading uses active counts so stale completions cannot leave it stuck.
Observed regression failures before fixes, then 36 project/editor tests and five
workspace tests passed. Agent full typecheck passed; independent review pending.
Native host session wiring and acceptance remain unfinished.

Native plugin wiring committed as cb73594 (10 files); only the plugin line from
main.rs was staged, preserving the unrelated B1 command registration. npm and
Cargo pins match 00e4dd5, both install and actual Rust check passed.
Parent typecheck99268 also terminal exit0. Transition UI RED reproduced missing
inert state, GREEN73795 passed five tests including draft node/value retention
and blocked CtrlK; busy overlay consumes existing shared-theme alias.

Independent review found stale refresh-versus-import ordering and Sidebar
post-reimport loadSegments bypass. project_transition_guards is fixing shared
file-list ordering and same-project open no-op (five new RED failures); focused
GREEN97812 and typecheck57461 were last reported live. editor_load_guards owns
Sidebar plus editorStore/tests to guard delayed segment loads and continuation
callbacks without erasing newer drafts. Neither guard slice is committed yet.
Portaled dialog operations and failed create/delete release recovery remain
native adapter integration responsibilities. Full migration is not complete.

## Dock tools and host coordinator

Committed project transition guards32e96a1 and editor/host foundation561fdc1.
Editor load boundaries now require active matching project/file context; project
loads require no selected file. Sidebar and restore callbacks recheck live state.
36 focused editor/sidebar/save tests passed. Coordinator exposes explicit
bootstrap/readiness, validates role/app/route identity, guards draft transfers,
serializes readiness, rejects stale shell callbacks and handles pending bootstrap.
14 coordinator tests, typecheck/lint passed. Independent review cleared both.
The coordinator is not yet connected to App, so native sessions remain incomplete.

Published shared-library PR #3:
https://github.com/jethac/tools-frontend-stack/pull/3
Branch housecat-panel-activation, commit caed7bc3f245381ad02ea312a156926c3a837933,
worktree B:\housecat\.worktrees\shared-ui-activation, stacked on PR2. Adds
DockingRegistration.panelActivation {panelId,requestId}. 55 docking/shell tests,
typecheck/diffcheck passed. Review's simultaneous-registration race reproduced
and fixed by normalizing before activation. No merge performed.

Pending consumer tool migration removes fixed EditorTools from EditorView and
registers six real tool docks (TM/QA/glossary/MT/notes/chat), one workspace/editor,
and navigation. Project layout preference version2 adds the tool group; welcome
remains version1. uiStore issues increasing activation IDs for tool commands and
concordance. New editorToolPanels integration test is RED against old shared pin:
QA stays hidden after command. npm install50332 is running for caed7bc3; poll it
to terminal, then run the integration test GREEN, typecheck/lint/build. Cargo
check for the same pin was started separately; get current handle from tool log.
Tool migration files are uncommitted. No actual new native acceptance yet.

## Latest dock verification

Install50332 and Rust check72122 terminal exit0 at caed7bc3. Consumer activation
RED against olddependency then GREEN6tests passed. Typecheck/lint/build14500
passed (normal877KB chunk warning). Tool dock migration committed0e51db1.
Browser runtime reacquired a live browser and newdemo tab after oldbrowser vanished.
At1024x768 rendered widths were176navigation/596workspace/240tools; document
scrollWidth1024. Targettextarea529x78 after compactworkbench height reduction.
Viewport override reset. Floatingcheck was interrupted by HMRprojectreset, so
it is not acceptance evidence. Actual native detach/return still unverified.

Native integration map is docs\implementation\NATIVE_SESSION_INTEGRATION.md,
created read-only-audit-derived bynative_domain_sync. Host Rust handlesDestroyed,
notCloseRequested; mainend refuseschildren safely. Coordinator is stillnotAppwired.

Active followups: editor_load_guards owns committedrefresh/editorStore/newtests,
including history remap and safe discardConflictedDraft() fetch-before-discard.
Reviewed stickyconflict needs real UI; draft_conflict_ui owns newDraftConflictNotice
andTargetEditor integration. editor_session_transport owns newlib/editorSession
selection-ID/acknowledgedintent protocol andTauri eventadapter. Sourceownsworkspace
must answer selection requests while frozenfordetach, butrejectwriteintentsuntil
ready/notbusy. No dirtytext replication. Nativebeforeaccept hydration, ownership
storeguards, committedinvalidations, CASdecision, Appwiring, OSclose andnative
acceptance allremain. LegacyupdateTarget doesNOTincrementedit_revision; do not
invent an ownsave-revisionconflict, but its nonCASwrite race is stillreal.

## Session transport and tool data (2026-09-07)

Committed9a6d59a adds editorSession transport, app-level useEditorWorkspaceData,
and TM requestguards. Ten transport tests, fifteen TM deferred tests, four
hook/App tests passed; scopedlint passed. Independent review cleared thisslice.
Whole typecheck was blocked only by concurrentlymissing discardConflictedDraft;
that store/UI slice remains uncommitted, so no claim currentwhole-treepasses.

editorSession.start() installs listeners only; caller explicitlyrequests/publishes
selection when hydrated. Remote messages contain selectionIDs, notdirtytext.
Intent dedup uses senderincarnationUUID+sequence highwater and256recentresults;
2050write regressionpasses andretiredduplicatescannotexecute. Notifications that
fail after successful execution donot turn acknowledgedwrite into failure.
Highwater state resets onreceiver recreation; parentintegration must preserve
sessionlifetime andnotretry uncertainrequests. Ownership hints arenotauthority;
receivingworkspaceowner rechecksready/busy/selection immediatelybeforeexecution.

EditorView no longerowns segment/TM/voice loading. Apphook loads independently,
passes segmentId toTM lookup, ignoresstats-onlychanges, andchecks segment.project_id
before queryingTM. Nativeintegration must coordinate thislocal loading with
remoteauthoritativeselection (notyetwired). TM requests independentlyinvalidate
match/concordance results, clearoldselectablematches, andaggregate searchingstate.

editor_load_guards is ACTIVE on two missing recoveryfixes: remaphistoryindices by
ID andimplement discardConflictedDraft fetchbeforediscard. Prior send_message
followups hadnottriggered idleagent; explicit followup_task nowconfirmedactive.
DraftConflictNotice/UI done5tests plus10TargetEditorregressions; missingstoremethod
was its onlytypecheckerror. Need review/retest thisslice thencommit. Nativeownership
guards, committedinvalidations/CASdecision, Appwiring/OSclose andacceptanceremain.

### 2026-09-07 native integration continuation

- Commit 68d8d29 adds central editor ownership guards, post-await scope checks, committed-conflict recovery with copy/discard UI, and the editor command dispatcher. Focused final run: 79 tests across seven files passed. Independent review caught stale batch acknowledgements, discard after ownership loss, and silent command denial; these were corrected.
- Native runtime and React adapter now join shared panel ownership to committed DB hydration and session intents. App passes the authoritative host to shared docking, acknowledges after rendering, freezes interaction (including portal input) during transfers, and shows runtime errors. Detached windows receive domain/event/native-close permissions. These integration edits are not yet committed.
- TM/MT results retain request-time project/file/segment context; insertion routes through the owner and rejects stale results visibly. Keyboard/menu/file selection routing is being integrated with the same dispatcher.
- Review identified project-wide null-file command rejection (fixed) and unrecoverable failed-startup windows (retry and safe close in progress). A retry control is outside the frozen input surface.
- Initial full frontend run: 246 passed, 10 failed; it overlapped agent RED tests and suffered five timeout failures under unconstrained worker load. One actual outdated EditorView test was corrected to include the app-level data hook (4/4 focused pass). Final full run must use two workers after agents finish.
- Latest parent native App checks pass (four tests across App and native App files); native shell/data/command checks passed 15 tests. Whole typecheck passed before retry additions. Cargo check is running for the capability change.
- Native WebView acceptance, standalone/fresh-install validation, and the final spec audit remain open. Legacy unconditional writes still need an explicit final correctness decision versus the uncommitted revision-checked B1 adapter; do not claim CAS protection from periodic refresh.

### Native integration verification checkpoint

All 267 frontend tests across 38 files pass with two workers. Whole lint and TypeScript/production build pass. Cargo check passes with secondary-window capabilities. Native retry preserves session sequencing/deduplication; clean failed startup can close, while dirty drafts and active child ownership still block destructive release. Keyboard recovery focus/exemptions are covered by App tests. Desktop executable build and real native acceptance are next; no full migration completion claim yet.

### 2026-09-07 final integration continuation (01:52 JST)

- Committed `3cccdbc`: native draft saves and confirmations use the revision-checked edit service and serialize confirmation with draft flushes. Fourteen core integrity tests, three desktop adapter tests, and focused editor regressions passed. This protects the normal editor path; legacy bulk/status/lock writers are not a completed global CAS migration.
- Committed `686a9bd`: shared stack pin `84dae409`, Windows Ctrl K hint (shared PR4), compact navigation/editor controls, native error dismissal, committed file-list refresh, and settings-save session lifetime fix.
- Committed `f5e0fc1`: autocomplete rejects stale asynchronous results after selection change/unmount. The preceding 284-test run had an unhandled teardown error; the corrected 289-test run passed without it.
- Clean detached checkout `shared-stack-clean` at `686a9bd`: npm ci, production build and locked native cargo check passed. Later dependency patches need an updated clean-checkout validation before final acceptance.
- Committed `13a9ed4`: patched Vite/Vitest and compatible dependencies, removed unused router/UUID/Dagre dependencies. npm ci, typecheck, lint and build passed; npm audit reports zero findings. Full frontend suite: 290 tests in 40 files, no unhandled errors.
- Actual native editor entry and Confirm persisted the target and two durable operations; readonly SQLite inspection showed reviewed status and revision 2. Restart reopened the saved text. However, Confirm then navigating to the next row blanks the actual native UI. A real-component App regression with a mocked native bridge passes, so the native-only cause is still under investigation; do not mark acceptance complete.
- Compact native acceptance also exposed wrapped grid text overlapping the next row. Resize-aware row measurement is in progress.
- Native diagnostic entrypoint edits are temporary and must be removed before final commit. Remaining acceptance includes resolving the blank screen, Settings save, fresh create/import/export, enlarged-layout verification, and final clean consumer validation.

### 2026-09-07 combined controls verification (02:33 JST)

- The preceding native crash investigation is resolved by `45a6da7`: native QA wire normalization and warning-only rendering. `1bc5a47` fixes wrapped-row overlap. Both were verified in the rebuilt native application; temporary entrypoint diagnostics were removed.
- Native Settings save followed by another successful revision-checked confirmation is verified. The fresh folder workflow remains incomplete because picker automation selected an unexpected fixture folder.
- Generic controls across characters, voice, context, prompts, Git, chat, glossary, TM, QA, MT, notes, settings and file dialogs now consume the shared library. Local context menus, obsolete CollapsiblePanel, unused autosave/TM hooks and obsolete generic CSS were removed. Domain-specific tree rows and range sliders remain intentional.
- Shared repository PR6 adds panel error containment; PR7 adds accessible context menus; PR8 corrects child-icon Buttons and label layout. JavaScript and Rust consumer pins match commit `03e947421f5f863dca22aec7ee77b8f0e296d1a8`. No PR was merged by this work.
- Dialog save/delete operations now retain failed drafts, prevent duplicate submissions and guard dismissal while pending. Glossary submission completions cannot reset a newer dialog/project/draft; the glossary dialog lives at App scope so detached tools can open it.
- Native auto-import exposed an initial hydration race. Only initial local hydration waits for imports and retries superseded clean reads; explicit handoff selections remain fixed and dirty drafts reject. Independent review found no blocker; native recheck remains pending.
- Combined validation: 339 tests across 52 files pass, whole TypeScript and lint pass, and production build passes. Latest native executable build is in progress. The build retains a bundle-size warning; this is not a completed performance acceptance claim.
- Responsive Import format cards and an explicit vertical picker prompt fix the compact modal overflow found in native acceptance. Current-source native geometry, final clean consumer installation, picker import/export, zoom and CSP diagnostics remain open. See the acceptance record for exact evidence and limits.

### 2026-09-07 residual controls and native roundtrip (02:54 JST)

- Committed `eeb9a9f` contains the broad shared-control migration and initial hydration fix. Clean checkout npm ci, frontend build and native custom-protocol build passed. The clean install audited zero vulnerabilities.
- Native create/import/edit/confirm/export/restart passed using the intended Windows fixture folder and native pickers. Readonly SQLite and XML assertions verified both reviewed translations and Japanese text. Light persistence, Dark switching, and compact Import layout are verified. The acceptance document records artifacts and exact limits.
- Final audit caught logout releasing authentication before native ownership. Logout now uses guarded session release; remaining children block main logout, secondary windows direct users to main, and missing/stale native dispatchers fail closed. Browser fallback still preserves failed drafts.
- Full residual-control inventory led to shared controls in batch translation/QA/pretranslation/search, status menus, find/replace/jump/propagation/statistics/TM import, setup/welcome, Git/chat, source/target actions, history/phase rows and glossary search. The unused old RightPanelToolbar and its obsolete tests were removed.
- Remaining raw elements are specialized translation input, autocomplete/match rows, tree/group/session navigation and a native range slider; they are intentional domain controls, not a second generic UI framework. Sidebar filenames now shrink with ellipsis and keyboard context-menu access remains available.
- Combined final source validation: 360 tests across 58 files, TypeScript and lint pass. An earlier unrestricted run timed out in two App integration tests while other work was active; the two-worker run passes. Updated native build and visual checks of these latest changes remain pending.
- Targeted zoom requests did not visibly change native WebView scale. Native 200% zoom and IME composition are not certified. Existing CSP configuration was not relaxed; full native console diagnostics remain open.
