# Native session integration map

Status: implementation design, not completion evidence. Read-only audit performed September 6, 2026; this document is the only artifact written by the audit agent. No Cargo, installation, or test commands were run for this audit. Source can change during the parallel integration work; reconcile this map with the implemented refresh foundation before editing.

## Required invariant

The shared native host owns panel IDs. The window owning `housecat.workspace` is the sole writable translation editor; it need not be the main window. One Rust SQLite database remains authoritative for committed records. Other windows may fetch committed records and carry selection IDs, but must never receive or create a replicated unsaved editor draft. Detached tools must still have useful context and acknowledged insert actions.

Generic window ownership, transfer, rollback, persistence, and host transport remain upstream responsibilities. The host uses its existing FlatBuffers contract. HouseCat domain events may follow the existing Tauri serde/event conventions; they do not replace or extend the host protocol with an ad hoc JSON schema.

## Source facts established by the audit

- `src/lib/windowHost.ts` has a coordinator with connect, ready acknowledgement, guarded detach/return, and project-transition hooks. It is not yet connected to `App` in the audited snapshot. Its guard flushes and checks dirty state before awaiting host operations, but does not itself prevent typing during those operations.
- `src/App.tsx` unconditionally registers global keyboard shortcuts. Its authenticated startup loads settings and projects, and its workspace contains project/editor views and global modals.
- `src/components/workspace/HousecatWorkspace.tsx` defines navigation, workspace, and six tool panels; persistence identity still hardcodes `windowId: 'main'` in the audited snapshot.
- `src/components/views/EditorView.tsx` owns segment loading, TM match lookup, context-dependent matching, and voice project initialization. A detached tool window without this view will not acquire these effects automatically.
- `src/stores/editorStore.ts` allows draft mutation in every webview. `setEditingTarget`, `insertMatch`, copy, case/tags, undo/redo, save/confirm/status/lock, propagation, and batch operations need a common ownership boundary. Its ordinary loading helper refuses dirty drafts and resets successful loads to the first row, so it is not a committed-refresh mechanism.
- `src/lib/api.ts` exposes revision-checked `segmentApi.applyEdit`, but editor save/confirm still use legacy `updateTarget` and `confirm`. `src-tauri/src/commands/edit.rs` calls the atomic, idempotent core edit service and fixes actor attribution inside the desktop adapter.
- Mutations also bypass editorStore: notes, replace, revision restore, file import/reimport, batch translation, voice, pretranslation, and historical git restore. `src/stores/voiceStore.ts` directly updates editor state after batch work.
- `src/components/tm/TMPanel.tsx` and `src/components/mt/MTPanel.tsx` call local `insertMatch`. Global shortcuts include compound insert-then-save actions. Detached execution cannot retain these local semantics.
- `src/components/notes/NotesPanel.tsx` appends an asynchronous note result to local state without checking that selection still matches the request.
- `src-tauri/capabilities/default.json` targets only `main` in the audited snapshot. Secondary windows need the actual shared-host label scope and relevant permissions.
- `src-tauri/src/main.rs` already registers `tools_frontend_host_tauri::init()` and manages the shared application database.
- The shared native implementation at `B:/housecat/.worktrees/shared-ui-host/crates/tools-frontend-host-tauri/src/native.rs` reclaims ownership on `WindowEvent::Destroyed`, not `CloseRequested`. Its `end_session` path persists the candidate and does not destroy children. Current shared-host behavior explicitly refuses session end while children remain: preserve that safe, visible refusal instead of implicitly closing other windows.

## Implementation order

### 1. Establish app lifecycle and one writable owner

Change `src/App.tsx`, `src/components/workspace/HousecatWorkspace.tsx`, and `src/lib/windowHost.ts`.

1. Create one coordinator per native App lifecycle and subscribe to its state. Register the project-transition hook before the secondary bootstrap opens its authoritative project.
2. Pass the session to the shared shell and use host identity/persistence scope. On a failed project transition that already released the session, reconnect the still-current project.
3. Derive editor writability from ready, ownership of `housecat.workspace`, and absence of host busy/project transition. Main/secondary status is not sufficient.
4. Freeze editor actions before flushing for detach, return, or session end; await pending save and verify clean state before moving panels. Restore interaction if operation fails. A visual overlay alone does not block store callers or asynchronous results.
5. Install domain listeners before readiness acknowledgement. Accept transferred workspace ownership only after required committed selection/data bootstrap. While ownership is pending, neither source nor destination may accept new draft actions.

Add the ownership guard centrally in `editorStore.ts`, covering every draft mutation and editor write action. UI disablement is useful feedback but not the enforcement boundary. Standalone browser behavior should remain explicit and local.

### 2. Share selection and load detached-tool context

Add `src/lib/editorSession.ts` and a session-level hook, with injected transport/store adapters for testing.

Domain selection messages need session/project/window identity, selection sequence, nullable file ID and nullable segment ID. Never transmit editing target, dirty flags, undo history, or document snapshots. Validate the sender against current workspace ownership and reject stale project/session/sequence messages.

New windows subscribe first, then request current owner selection. The owner answers and announces subsequent ID changes. Nonowners fetch committed records/context and apply selection without marking dirty. Selection application must not depend on the ID being present in a stale filtered list.

Move reusable selection-derived data effects out of `EditorView.tsx`: segment/context initialization, TM lookup, and voice project initialization must exist wherever the relevant tools mount. Cancel or generation-check asynchronous TM/QA/MT work. A result must retain its originating segment identity before it can be inserted.

Detached navigation must send file/segment navigation requests to the editor owner. Letting its `projectStore.selectFile` operate independently would leave the visible editor and tools inconsistent. Project switching remains restricted to the main session coordinator.

### 3. Route editor intents to the owner

Expose an acknowledged domain action API for insert, copy-source, confirm, and navigation. A request includes a unique request ID, target segment ID, selection sequence and owner generation/identity. Only the current workspace owner executes it. Reject mismatched selection or ownership; do not apply it to whichever segment is now active.

Deduplicate requests and return success/error acknowledgements. Surface timeout/unavailable-owner errors. Do not silently retry uncertain confirm/navigation requests after ownership changes. Insert payload text represents a requested edit and becomes dirty only in the owner store; it is not dirty-state replication.

Change `TMPanel.tsx`, `MTPanel.tsx`, `useKeyboardShortcuts.ts`, `Sidebar.tsx`, and workspace `actions.ts` to use these boundaries. Compound keyboard actions such as insert-and-save must be one owner intent, not two calls against a nonowner store. Workspace-only shortcuts and mutation dialogs require ownership/transition gating.

### 4. Refresh committed records without losing drafts

The `editor_load_guards` work is implementing the refresh foundation concurrently. Integrate that implementation rather than duplicating it. Required behavior:

- Separate refresh from initial navigation/load. Merge committed rows by ID, recompute filters and selection index, and preserve selection ID and navigation context.
- Preserve active dirty text, dirty flag, and its original committed baseline/revision. Refresh other rows and safe metadata independently.
- Ignore obsolete project/file/request responses. If an active dirty row disappears, retain recoverable draft and report the conflict.
- Keep passive windows clean and update their selected committed record/context.

**Open correctness decision: compare-and-swap (CAS).** Preserving dirty text alone does not prevent a later legacy save overwriting an external commit. Do not advance the draft's expected revision merely because refreshed committed data arrived. The complete solution must use the existing revision-checked edit API for active draft save/confirm, or explicitly block saving after a baseline conflict with a clear recovery action. This choice remains subsequent work; refresh completion is not evidence that this race is solved.

Committed invalidations should originate after successful Rust database mutation, not solely from frontend save handlers. Extend appropriate commands in `src-tauri/src/commands/` (`segment.rs`, `edit.rs`, and file/project/revision/git/voice/batch mutation paths) with a common invalidation helper. Include project identity and affected segment/file IDs or project-wide scope. Cover notes, save/confirm/lock/status, replace, restore, import/reimport, pretranslation and batch writes.

Coalesce refreshes of rows/context/stats/tool inputs. Subscribe before initial fetch and refresh on focus to recover ordinary missed events. A monotonic invalidation sequence supports ordering. Event publication failure must not report an already committed database mutation as failed. Existing API commands remain authoritative.

Replace `voiceStore`'s direct editor state write with the shared committed merge action. Make `NotesPanel` note completion selection-safe and reflect its committed change in other windows. Review `FindReplaceDialog.tsx`, `SegmentHistoryPanel.tsx`, and batch dialogs for direct writes and refresh bypasses.

### 5. Guard native OS close and ownership return

Add a native close lifecycle module and capability entries for actual shared secondary labels, required event access and close operations.

On `onCloseRequested`, prevent close synchronously, guard duplicate requests, freeze actions, await pending save, and require a clean draft. A secondary then returns panels through the host before completing close once. Save or return failure keeps the window open, restores interaction, and displays the error. Dispose listeners safely if registration resolves after unmount. Browser `beforeunload` is only a browser fallback.

For main-window close, invoke guarded session end. **If children remain, preserve the host's refusal and show that detached windows must be returned or closed first. Do not request remote flush and implicitly close children.** Once no children remain, main can flush its owned draft, end the session, and close. Project transitions obey the same refusal. Parent destruction recovery must not be presented as an ordinary save mechanism.

The host's confirmed `Destroyed` handling is compatible with the frontend guard: ownership is not reclaimed merely on a close request. Verify actual runtime ordering and prevent accidental recursive close handling when completing an authorized close.

## Shared-host versus HouseCat work

Straightforward HouseCat work: lifecycle wiring, capability scope, writable guards, domain selection/intents, committed refresh, detached-tool effects, and close handling. These are authorized implementation steps, not reasons for user permission requests.

Shared-host contracts to inspect and test: authoritative ownership identity/generation, transfer acceptance timing, return failure rollback, readiness subscription timing, and explicit refusal to end sessions with children. Reusable fixes belong upstream and in its PR. Do not implement a second local ownership registry or host persistence format.

Remaining correctness dependency: decide and implement draft CAS/conflict handling; catalog every committed mutation source. Neither is solved by merely rendering detached panels.

## Verification map

Add focused tests alongside `editorSession`, `windowHost`, editorStore, App/workspace, tool panels and native close lifecycle:

1. Two simulated windows: a tool receives owner selection and committed target, never unsaved text; detached TM obtains matches.
2. Insert changes only owner draft; nonowner mutation entry points and shortcuts cannot create dirty state.
3. Wrong-session, stale-selection/result, obsolete-owner and duplicate requests have deterministic rejection/deduplication; confirm executes once.
4. Committed refresh preserves dirty text and baseline revision, filters and selection; late responses cannot overwrite newer context; removed dirty rows remain recoverable.
5. Detached note commit refreshes owner metadata without erasing owner draft; late note result cannot append to another segment.
6. Detach freezes edits before flush; failed save/accept/transfer retains correct ownership and draft. Hydrated destination alone becomes writable.
7. Secondary OS close save failure prevents return/close; success returns and closes once; return failure stays open.
8. Main close/session transition with children is visibly refused and leaves all child windows untouched; no-child close succeeds after flush.
9. Unmount/remount cancels subscriptions and ignores late transport/fetch callbacks.
10. CAS conflict leaves draft intact and blocks silent overwrite; idempotent retry reuses the operation identity appropriately.

Native integration must exercise titlebar close, real secondary permissions, panel ownership timing and session-end refusal. Mocked React tests cannot prove those native properties. Run appropriate tests only in the implementation phase; this audit itself did not run them.

## Implemented synchronization decision (2026-09-07)

The initial consumer integration uses coalesced authoritative DB refresh once per second and on focus, draining pending refresh before ownership hydration. It does not depend on a notification from every legacy/CLI write path. Only committed rows and selection IDs cross windows; dirty text stays with the acknowledged workspace owner. Retry preserves the existing session and request deduplication. Revision-checked writes remain a separate unresolved correctness boundary; periodic observation does not prevent unseen concurrent unconditional writes.
