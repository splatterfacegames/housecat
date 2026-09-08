# L11-01 UI and native baseline audit

## Scope and evidence status

- Assigned source commit: `e661f82e9ada9f43cbd478e4f362dfc41131b91d` on `attack/l11-01`; the checkout HEAD matched before inspection.
- Packet Git blob: `807f4948f9cca613e58c725e69011af741a5d815` (`docs/implementation/attack/packets/L11-01.md`).
- Shared-library pin: `a1c75dcc2127453443f25007a966428fb526f9d0`.
- The required repository desktop-testing instructions were read at `.agents/skills/testing-housecat-desktop/SKILL.md` before considering a native run. Its Linux-specific launch steps do not supply a Windows binary or a build lease for this checkout.
- **Native result: not run.** This worktree has no `target\\debug\\housecat.exe`; the only located HouseCat executable was `B:\\housecat\\.worktrees\\replay\\target\\debug\\housecat.exe`, SHA-256 `EBDAFC569479D1B52367A575869A458293280C4C18827389DCCF9E84314C88A0`, built from source `6e2e89cddd11c4aa928bea8f5d16257b81f4ce9a`. It is a different source tree and is excluded as product evidence for `e661…`. The L02 Cargo build lease is unavailable, so no build was requested or run.
- No personal database, profile, user files, whole-desktop capture, browser screenshot, jsdom geometry, synthetic IME claim, or rival run was used.

The fixture in `tests/acceptance/competitive/ui/ime-autocomplete-1024-150.json` is synthetic input only. It supplies long Japanese file/project labels, source/target text, tags, notes, and nonempty TM results. Its JSON validation is neither a native run nor a competitor oracle.

## Current source route and baseline

`HousecatWorkspace` creates the docked workspace and tool panels (`src/components/workspace/HousecatWorkspace.tsx:17-69`); its workspace panel has `minWidth: 320`, and `createEditorToolPanels` sets a `240 × 180` minimum for each non-editor tool panel (`src/components/workspace/editorToolPanels.tsx:13-21`). `EditorView` is the workspace child (`src/components/views/EditorView.tsx:18-188`), with a scrollable main column, a grid floor of 180px, and a source/target card sized to content rather than a percentage. This is source-derived support for the intended compact behavior, not a native resize result.

`SegmentGrid` owns the filter/batch/search toolbar and virtual rows (`src/components/editor/SegmentGrid.tsx:338-689`). It explicitly wraps the toolbar but still includes a 288px search block, two selects, QA control, progress, and three aggregate buttons. Its header uses fixed 120px ID, 48px status, and 80px match columns (`:646-650`). Whether this produces enough visible rows at 1024×768/150% is unverified until the exact native binary is leased; no rectangle claim is made.

`SourcePanel` and `TargetEditor` own the active source/target card. `TargetEditor` has a two-line 76px text-area floor and a non-wrapping `justifyContent: space-between` footer (`src/components/editor/TargetEditor.tsx:403-432`, `:493-635`). Long labels and visible TM/tag actions therefore need a native clipping check at the defined matrix. The footer navigation controls at `:582-609` are icon-only but have title attributes; screen-reader naming/announcement remains native/assistive-technology unverified.

The editor focus path is concrete: `TargetEditor` focuses its textarea on segment change (`:105-108`) and after insertion (`:124-126`, `:481-484`). `SourcePanel` installs Ctrl/Cmd+Shift+C via a document listener (`src/components/editor/SourcePanel.tsx:58-80`), and `useKeyboardShortcuts` provides global and input-field shortcuts (`src/hooks/useKeyboardShortcuts.ts:90-687`). The shared command catalog is in `src/components/workspace/actions.ts:20-189`. This establishes route reachability only; keyboard-only native traversal, menu/context-menu operation, and detached-window recovery remain unverified.

No `dir`, CSS `direction`, or target-locale-to-direction mapping was found in the inspected editor route. `WhitespaceRenderer` can display bidi control characters, but it does not establish RTL caret/selection handling. Native RTL editing is unverified. The same source route has no `isComposing`, `onCompositionStart`, or `onCompositionEnd` guard in `TargetEditor` or `AutoComplete`; that produces the first proposal below.

## First defect-specific proposal: IME Enter accepts autocomplete

### Classification

**Source-derived defect candidate; native reproduction pending.** The CafeTran scenario requires Japanese IME Enter to commit a candidate without accepting an autocomplete suggestion or confirming the segment. This is not asserted as a reproduced native failure because no exact binary is available.

`AutoComplete` registers a window `keydown` listener (`src/components/editor/AutoComplete.tsx:327-352`). When open, its `Enter` and `Tab` branch consumes an unmodified key, calls `preventDefault()`, and calls `selectSuggestion` (`:331-345`). It does not inspect `KeyboardEvent.isComposing` or composition lifecycle. `TargetEditor` opens it via Ctrl/Cmd+Space (`src/components/editor/TargetEditor.tsx:225-248`) and passes its selection callback at `:438-490`. Therefore a native Japanese IME candidate-commit `Enter` with an open popup can be routed as an autocomplete acceptance instead of reaching the input method.

### Proposed narrow presentation contract

Owner files: `src/components/editor/AutoComplete.tsx`, with a focused test only if the implementation needs parent composition state in `src/components/editor/TargetEditor.tsx`. No L02 store, operation, command-catalog, database, TM service, generic Button, dock, or L12 files change.

Add a local event guard whose input is `Pick<KeyboardEvent, 'isComposing' | 'keyCode'>` and whose output is `boolean`: it returns true for a composing event (`isComposing === true`) and optionally the browser's legacy composition key code `229`. While true, autocomplete must return without `preventDefault`, without changing its index, and without selecting/closing. For ordinary unmodified `Enter`/`Tab`, current suggestion selection remains unchanged. Modified chords remain owned by the editor/global routes as they are today.

No new error type or IPC input/output is required. A composing key causes no selection callback and therefore no `setEditingTarget`, history push, segment navigation, confirmation, operation receipt, or database write. Existing `SuggestionOwnership` identity checks remain authoritative for a later explicit selection; the guard must not relax its project/file/segment/generation/request-token checks.

### Before/after acceptance

Use the isolated fixture and open autocomplete on `l11-segment-2` with a visible TM suggestion.

| Event | Before candidate behavior | Required after behavior |
|---|---|---|
| Native Japanese IME candidate commit `Enter`, `isComposing=true` | Source route can prevent the IME event and call suggestion selection. | Textarea commits only the IME candidate; popup/index remain unchanged; no confirm, navigation, or persistence action. |
| Ordinary unmodified `Enter`, `isComposing=false` | Accepts selected autocomplete item. | Same behavior. |
| Ordinary unmodified `Tab`, `isComposing=false` | Accepts selected autocomplete item. | Same behavior. |
| Ctrl/Cmd+Enter, any popup state | Owned by the existing editor/global route. | No change; only execute after composition has ended. |

The native acceptance capture must show the exact `e661…` descendant binary source SHA, isolated DB/profile paths, logical 1024×768 window at 150%, and the input method actually used. Repeat at 100% and 200%, dark/light themes, and small→large→small resize. A real IME composition is mandatory for acceptance; a DOM event or browser screenshot may only test a handler and cannot close this native gate. Test keyboard focus/Tab order, screen-reader accessible names and announcements, and RTL separately; neither is certified by this proposal.

### Staged implementation after L00 accepts ownership

1. Add the composition guard to autocomplete's listener and a focused handler test that dispatches `isComposing: true` Enter with the popup open.
2. Run the focused frontend test plus typecheck; do not change command ownership or store mutation semantics.
3. Build only under the allocated native lease; create a fresh fixture DB/profile from the JSON input and record binary source SHA and artifact paths.
4. Perform the defined native matrix, including authentic Japanese IME, and record any independent accessibility/RTL failures without expanding this repair.

## Required native matrix and unresolved gates

At 1024×768 logical/150%, inspect toolbar geometry, icon hit targets, spacing, visible rows, source/target clipping, focus, keyboard traversal, tags, notes, and nonempty TM results. Then run 100% and 200%, both themes, and 1024×768 → 1400×900 → 1024×768. Use a separate temporary directory for both database and WebView profile; do not touch personal data. Capture the window only, never the desktop.

The following are intentionally unresolved: actual native geometry, real IME composition, assistive-technology exposure, contrast, RTL caret/selection, dock drag/overflow behavior, and any claim about CafeTran behavior beyond its documented scenario. Existing source comments and unit tests cannot replace these gates.

## Fixture validation record

Command to run from the repository root:

```powershell
python tests/acceptance/competitive/ui/validate_ui_fixture.py tests/acceptance/competitive/ui/ime-autocomplete-1024-150.json
```

Expected exit code: `0`. It uses Python standard-library JSON only, validates the fixture shape and exact matrix, and prints that native acceptance is not implied.
