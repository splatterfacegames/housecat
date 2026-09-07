# Shared UI native acceptance — 2026-09-07

The first desktop acceptance used the production frontend built at Housecat f85223b, shared stack caed7bc3, and a debug desktop executable with custom-protocol assets. The working tree also contained the earlier uncommitted B1 operation adapter; this run is not a clean-checkout reproducibility claim.

The database was cloned through SQLite backup into `artifacts\native-acceptance\housecat.db` from the existing dedicated smoke fixture (one project, two segments). WebView data used a separate fixture directory. The personal database was not opened.

Verified in the real Windows WebView:

- Opened the fixture project in project-wide mode; selected row and source/target loaded.
- Opened the shared command palette from its button and Ctrl+K from the focused editor.
- Moved the workspace panel to a second native window. The main retained navigation/tools and unmounted its editor; the child displayed the same committed selection.
- Main OS close was refused with `Secondary windows or pending transfers remain`; both windows stayed open.
- Invoked Copy source to target through the main window palette. The child showed the new target as unsaved while its grid retained the committed translation.
- Returned the child to main. The child closed, the main editor reacquired the selected row, and the database and target editor both contained the saved new target.
- Requested main OS close after return. Final process-exit confirmation is recorded with the later checks.

Native automation initially used foreground input. When unrelated desktop windows obscured captures, that command attempt was discarded. Subsequent command and return checks used mouse messages targeted only to the fixture window's renderer and isolated PrintWindow captures, avoiding desktop focus dependence. The invalid foreground screenshot is not acceptance evidence.

Evidence is in ignored local artifacts: `keyboard-palette.png`, `child-after-detach.png` (partly occluded), `native-remote-draft.png`, and `native-return-main.png`. The latter two use isolated window captures.

Found during acceptance and corrected afterward: Windows launcher displayed the Mac shortcut symbol (shared PR4, commit84dae409dd9e4a64d8f99c43e4a4e3fce81aad81); stale close error lacked dismissal; compact navigation wrapped excessively; compact editor controls left too little grid space.

## Later native verification at 45a6da7

A clean checkout installed and built the frontend and custom-protocol desktop executable. The fixture used an isolated database and WebView directory throughout.

- Typed and confirmed the first translation. Readonly database inspection showed reviewed status and revision 2; restarting restored the saved text.
- Confirm followed by automatic navigation exposed a native QA wire mismatch that crashed the application. The API now normalizes native issues. The rebuilt application advanced and displayed the actual empty-target QA issue without crashing (`native-confirm-advanced.png`, `native-qa-contract-fixed.png`). The temporary diagnostic entrypoint was removed.
- Wrapped segment rows overlapped at 1024 by 768 logical pixels. Per-grid height caching and ResizeObserver measurement corrected the native rendering (`native-wrapped-rows-fixed.png`).
- Opened Settings, previewed Light, and saved. Entering and confirming the second translation afterward persisted reviewed status and revision 2, confirming that saving settings did not dispose the native workspace session (`native-settings-saved-light.png`). Restart persistence of that theme selection remains to be checked.
- New Project completed, but automatic fixture-file import changed the selection during initial hydration and caused a recoverable connection error. Retry recovered. A later scoped fix waits for initial imports and rereads superseded clean data; native verification of that fix is pending.
- Folder-picker automation selected an existing fixture folder instead of the intended empty folder. This is not evidence that the intended fresh create/import/export workflow passed. No personal data was used.
- Import format cards overflowed the modal at compact width. Responsive columns and shrinkable, wrapping cards are now implemented; rebuilt native geometry is pending.

## Current integration checkpoint

The consumer pins shared JavaScript and Rust dependencies to `03e947421f5f863dca22aec7ee77b8f0e296d1a8`. Reusable panel error recovery, context menus, and Button icon/layout corrections are filed as shared repository PRs 6, 7, and 8. We have not merged them.

Combined frontend validation passes: 339 tests in 52 files, TypeScript and lint. Remaining final acceptance includes the current native rebuild, correct picker-path import/export, enlarged native UI, CSP diagnostics, and clean installation of the final committed consumer. Earlier native evidence does not certify all later control changes. Legacy bulk/status/lock writes are not a completed global revision-check migration.

## Clean native roundtrip at eeb9a9f

Fresh npm ci, production build and locked custom-protocol desktop build passed from the detached consumer checkout; npm reported zero audit findings. The first working-tree native build ended without a completion result and was not counted. The clean build completed successfully in 1m26s.

The rebuilt native application retained the saved Light theme. Create Project selected the intended `artifacts\native-acceptance\roundtrip-project` folder through the native picker. The automation now uses cross-process edit messages and reads the field back before accepting it; the former SetWindowText approach did not set the other process's edit control.

Imported `fresh-import.xlf` through the native Open dialog, selected each row, typed French targets, and confirmed both. Export used the native Save dialog. Its format filter appended `.xliff`, producing `fresh-export.xlf.xliff`. Readonly SQLite and XML assertions verified the exact project path, both reviewed segments with revision at least 2, and matching source/target pairs including Japanese text. Closing, restarting, and reopening the project restored both translations.

Evidence: `native-fresh-project.png`, `native-import-layout-fixed.png`, `native-fresh-translated.png`, `native-fresh-restarted.png`, exported XML, and `verify_roundtrip.py` in the ignored acceptance artifacts. The compact Import dialog has no horizontal clipping and its picker prompt is vertically arranged. Folder/toolbar icons render with shared Button. This run also exposed a file-tree horizontal overflow; a later sidebar fix still needs rebuilt visual confirmation.

The final code audit found logout bypassing native release and remaining bespoke status/batch/search controls. Corrections are being integrated after this native run. This roundtrip does not certify those later changes, native 200% zoom, IME composition, or complete CSP diagnostics.

## Residual-control native verification at 0c17b5b

The clean consumer frontend and locked native build passed. The dependency pins and installed package were unchanged from the preceding clean npm ci. All 360 frontend tests in 58 files, TypeScript and lint pass. The earlier unrestricted run's two App timeouts did not recur with two workers.

- Dark theme persisted after restart. At 1024 by 768 logical pixels, the file tree truncates names and no longer forces a horizontal scrollbar. Shared source/target and row actions render their icons.
- The shared status menu opened with the current status disabled; Escape closed it and restored visible trigger focus (`native-shared-status-menu.png`).
- Wide 1400 by 900 logical layout rendered the full editor and navigation (`native-final-wide-dark.png`).
- Detached the workspace again. Main logout was refused with `Secondary windows or pending transfers remain`; both windows stayed alive (`native-logout-refused.png`). Returning the child restored the main editor. After dismissing the prior error, main logout succeeded and showed the login screen (`native-logout-after-return.png`).
- Native stderr contains fixture database initialization only, without errors for this run. This log does not capture the full WebView console and is not comprehensive CSP certification. Shared styles visibly render, and the preexisting CSP was not relaxed.
- The shared bookmark button needed more reserved space beside segment IDs. A two-line spacing/typography follow-up is being built after this run. Four relevant row/welcome tests pass.

Review is published as draft Housecat PR19 against the actual foundation branch `shared-ui-foundation` (`9b47da4`). Remote master diverges from that foundation; this PR does not claim integration with master. Shared library PRs 6–8 remain open. Native 200% zoom and IME composition remain unverified; targeted zoom input did not alter visible WebView scale.

Final spacing follow-up `251c1d3`: clean production and locked native builds passed. The rebuilt compact native editor shows the bookmark, segment ID and lock without overlap (`native-final-row-spacing.png`). Exact fixture database/export assertions still pass. The fixture application was closed after verification. Remaining acceptance gaps above are unchanged.

## Shared-stack bump to bdade495 and IME guards

The consumer now pins shared JavaScript and Rust to `bdade495f02b27203bf3b9b80396a93f10e63c14`, the tip of tools-frontend-stack main, moved from `03e94742` at the user's instruction to take the latest. The old pin is a strict ancestor (main 48 ahead, 0 behind), so nothing the migration relied on was dropped. Shared PRs 7 and 8 were closed rather than merged, so their context-menu and button-icon work was never in the old pin either.

Before the bump, ten Enter handlers in the domain panels were found to lack the composition guard the editor, autocomplete and global shortcut paths already applied. Composing a Japanese term and pressing Enter to commit the candidate ran the handler against half-composed text: concordance searched the kana prefix, LLM chat sent the partial message, segment search jumped, and the glossary saved a fragment as a term. `lib/composition.ts` now carries the shared `isComposing` predicate and all ten sites use it. This is app-owned domain code, not shared infrastructure.

Validated on the installed consumer at the new pin: typecheck, lint, 364 frontend tests in 59 files with two workers, production bundle, `cargo check --locked` and the locked custom-protocol native build. npm audited 488 packages with zero findings. No generated Tauri schema changes resulted.

Two consumer-contract details of the package were checked rather than assumed,
after another consumer of the same library raised them. The package declares
exactly one public CSS entry, `./ui/styles.css`; the per-area stylesheets are
internal and unexported, so importing one would fail a strict consumer.
Housecat imports only `@jethac/tools-frontend-stack/ui` and that single public
stylesheet, whose export carries `dist/ui/styles.d.ts`. The package is also
ESM-only — every JS entry declares an `import` condition and no `require` — and
Housecat is `"type": "module"` with no `require()` of it anywhere, so that
constraint is satisfied too.

Native verification of the rebuilt binary, isolated fixture database and WebView directory throughout:

- The application launches clean; native stderr shows fixture database initialization only. Dark theme persisted from the earlier run.
- The full editor renders on the new stack: project navigation, segment grid, source/target panes, and the TM/QA/Terminology tool tabs. The native QA issue displays as a normalized warning without crashing, so the API-boundary normalization still holds against the new shared controls.
- Space text entry is intact. Typing into the target textarea preserved every space, updated the word count and set the unsaved marker, and did not maximize a panel. Two independent mechanisms protect this: Housecat registers no `viewport: true` panel, so the shared Space hotbox never arms, and the hotbox additionally bails on a focused textarea and on `isComposing`.
- The revision-checked save path works end to end. Confirm persisted `Welcome home. Native save checked. Space OK here.` as reviewed with `edit_revision` 4 in `Native UI acceptance`.
- `verify_roundtrip.py` still passes against `Native final roundtrip`, so the accepted fixture assertions are undisturbed.

Screenshots: `edit-step1-opened.png`, `edit-step2-typed.png`, `edit-step2-target-crop.png`, `edit-step3-confirmed.png`.

### Dock sizing defect found, reported upstream

The dock workspace never lays out larger than the viewport present at application start. From a fresh launch at the configured 1400x900 logical window, shrinking to 1400x1000 physical re-flows correctly (panel box x 15..1386, bottom y 953), but growing to 2600x1600 physical leaves the panel frozen at x 15..2107, bottom y 1358 — roughly 490px of dead space to the right and 240px below. The frozen size matches 1400x900 logical at this machine's 150% scaling. The state persists indefinitely; it is not a paint or capture artifact, and window resizing used `SetWindowPos` rather than synthetic input.

This is pre-existing rather than a consequence of the bump: `DockWorkspace.tsx`'s bounds/ResizeObserver block, `docking/model.ts`, `docking/docking.css` and `WorkspaceShell.tsx` are byte-identical between `03e94742` and `bdade495`. Earlier native runs used only fixed 1024x768 and 1400x900 logical windows and never grew one, which is why it was not caught before.

Reported upstream rather than patched locally, since the dock surface is shared infrastructure:

- jethac/tools-frontend-stack#25 — dock workspace never grows beyond the launch viewport.
- jethac/tools-frontend-stack#26 — dock panel border sits flush against the window frame; a 2-3px inset is wanted.
- jethac/tools-frontend-stack#27 — the dock hint advertises Space shortcuts even when the consumer registers no viewport panel, as Housecat does not.

Evidence: `dock-cap-1400x1000-fits.png`, `dock-cap-2600x1600-stuck.png`.

### Still unverified at this pin

Native 200% zoom and real IME composition remain unverified; the available automation cannot drive WebView2 zoom or cross-process IMM composition, and the Housecat-side IME fix is covered by unit tests rather than a native composition run. Comprehensive WebView console and CSP diagnostics are still outstanding — native stderr is not the WebView console. Detach/return, guarded logout, Light theme and the compact/wide layout passes were verified at `251c1d3` and have not been repeated against `bdade495`; the shared docking and controls changed in that range, so those earlier results do not automatically carry over.

### WebView console and CSP diagnostics

Captured with a temporary in-page collector that proxied `console.error`/`warn`
and listened for `error`, `unhandledrejection` and `securitypolicyviolation`,
rendering the results into an overlay a window capture could read. The overlay
was styled through CSSOM properties only, never a `<style>` element or a style
attribute, so the instrumentation could not itself trip `style-src` and
pollute its own report. It was removed after the run and the binary rebuilt
without it.

The desktop policy is unchanged by the migration:

```
default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline';
img-src 'self' data: blob:; font-src 'self' data:; connect-src 'self' http: https:
```

The first instrumented run reported `csp:1 err:1` at startup:
`style-src-elem blocked inline @http://tauri.localhost/assets/index-*.js`,
plus a resource-load failure from the same blocked element. Tauri adds a nonce
to the desktop `style-src`, and under CSP3 a nonce disables `'unsafe-inline'`
for that directive, so the two `<style>` elements Housecat injected at runtime
without a nonce were dropped: `blink` from ChatMessage at module scope, on
every launch, and `slideInRight` from SegmentHistoryPanel. The streaming cursor
and history slide-in never animated in the native app. Both are static
keyframes and now live in `index.css`, a `'self'` stylesheet.

After the fix, startup, opening a project and opening the chat panel each
report `csp:0 err:0 warn:0`. Evidence: `csp-startup-overlay.png` (before),
`csp-after-fix-overlay.png` and `csp-chat-overlay.png` (after).

This closes the CSP half of the outstanding diagnostics item for the surfaces
exercised — startup, project open, editor, and the chat panel. It is not a
claim that every screen has been walked; panels not opened during this run
were not observed.

The shared theme/token injection path needs no change: `AppStyles` and
`HousecatWorkspace` already read the bootstrap style nonce, and the shared
package injects no `<style>` elements of its own.

### Native ownership re-verified at bdade495

The shared host and session code changed in this pin range — `packages/host`
`session.ts` and `browser.ts`, and `tools-frontend-host-tauri`'s `registry.rs`
by over a hundred lines — so the detach/return and logout results from
`251c1d3` could not be assumed to carry over. The whole sequence was re-run
against the rebuilt binary, driving the panel's own move control rather than
the old hard-coded coordinates, with input posted only to the fixture
renderers:

- Opening the Workspace panel's move dialog offered Dock left/right/top/bottom,
  Add as tab, Swap panels, Float in workspace and Move to new window.
- Move to new window created the `Project workbench` child, which hydrated the
  committed rows — both segments, the saved target including the text typed
  earlier, reviewed status, `Segment 1 of 2 · reviewed`, `EN → FR · 2/2`.
- The main window unmounted its editor and kept navigation and the six tool
  tabs, so single editor authority held (`detach-main.png`, `detach-child.png`).
- Log out with the child alive was refused with `Secondary windows or pending
  transfers remain`, and both windows stayed open (`logout-refused-newpin.png`).
- Return to main closed the child and the main editor reacquired the selection
  with both translations intact (`return-main-newpin.png`).
- The refusal banner persists until dismissed, as before. After dismissing it,
  log out succeeded and showed the login screen (`logout-success-newpin.png`).

`verify_roundtrip.py` still passes afterwards and the edited fixture segment is
unchanged at `edit_revision` 4, so the sequence neither lost nor double-applied
a write.

### Native zoom: the app had none, and now does

The repeated failures to establish 200% zoom in earlier runs were not an
automation problem. Housecat exposed no zoom at all: `zoom` appears nowhere in
its source or in the shared shell's bundle, and `tauri-utils` 2.8.1 defaults
`zoom_hotkeys_enabled` to `false`, which Housecat never overrode. Ctrl+Plus
therefore never reached WebView2, and posting Ctrl+mouse-wheel to the renderer
changed nothing (the capture was pixel-identical). The only user-reachable
scaling was the editor/source/target font-size settings, which scale
translation text but not the interface.

`zoomHotkeysEnabled: true` is now set on the window. This is a deliberate
one-line product change, made because the spec lists 200% zoom as an
acceptance criterion and a desktop translation tool with no interface zoom is
an accessibility gap; it is easy to revert if unwanted.

With it enabled, Ctrl+Plus was driven through `SendInput` on the deliberately
focused fixture window — `PostMessage` cannot carry modifier state, since
`GetKeyState` reads thread-local input. The helper asserts the fixture is
actually foreground before sending and refuses otherwise, and evidence is still
taken with occlusion-independent `PrintWindow`. Five presses reached 200%
(`zoom100.png`, `zoom200.png`).

At 200%:

- The interface scales proportionally and stays legible. Panels keep their own
  scrollbars, nothing overlaps, and the status bar stays readable.
- **The whole menu bar disappears.** At 200% the CSS viewport falls to roughly
  700px, tripping the shared shell's `@media (max-width: 860px)` rule, which
  sets `.atelier-menu-bar { display:none }`. Its intended replacement,
  `.atelier-mobile-views`, renders nothing for a consumer that registers no
  viewport panels — which is Housecat, the same root cause as
  tools-frontend-stack#27. File, Navigate, Editor, Panels, Application, Account
  and Help are all unreachable from the bar at that scale.
- The mitigation holds: the media query keeps `.atelier-command-trigger`, so
  the magnifier and its `Ctrl K` hint remain visible and every menu action is
  still reachable through the command palette, which is why this is a
  degradation rather than a dead end.
- A horizontal scrollbar appears on the dock surface. Content scrolls rather
  than clipping.

Zoom does not survive a restart — WebView2 zoom is per-session, so a user who
zooms for accessibility must do it again each launch.

### Light theme and layouts at bdade495

Theme was changed to Light through the shared SettingsScreen — which rendered
its categories, search field, theme select, checkbox and number fields
correctly — and saved. The whole interface switched cleanly with no dark
remnants (`light-theme-newpin.png`). After a restart the Light selection
persisted (`light-compact-newpin.png`), so saving settings still does not
dispose the native session.

At 1024x768 logical (1536x1152 physical) in Light, navigation names ellipsize
rather than forcing a horizontal scrollbar, all three regions stay visible, the
wrapped Japanese row `Good morning, 日本語.` does not overlap the row beneath
it, and the bookmark, segment ID and lock in the selected row do not collide.
The wide 1400x900 logical layout also renders correctly in Light
(`light-wide-newpin.png`).

### Native IME composition: tested, and blocked for a specific reason

This was previously recorded as "not automatable". That was too vague, so it
was pushed until the failure had a measurement behind it.

A Microsoft Japanese IME is installed on this machine (`0411:{D5A86FD5-...}`),
so a genuine composition was worth attempting rather than synthesising one.
Faking it with posted `WM_IME_*` messages cannot work in any case: Chromium
reads the composition string with `ImmGetCompositionString` against its own
thread's `HIMC`, so a synthesised message has no data behind it.

Three escalating attempts were made against the real IME:

1. `PostMessage(WM_INPUTLANGCHANGEREQUEST)` to the top-level window, then
   romaji through `keybd_event`. Nothing appeared at all.
2. A sanity check first, to separate the two halves: `keybd_event` with the
   fixture focused typed `XY` straight into the target textarea, taking it from
   49 to 51 characters. So input delivery works and the click had focused the
   right element.
3. `AttachThreadInput` onto the fixture's UI thread, then
   `ActivateKeyboardLayout`, plus the change request to both the focused HWND
   and the top-level window — the textbook cross-process sequence. The helper
   then reads the layout back:

   ```
   attached=True renderer layout=0x0409 (want 0x0411)
   ```

   The layout does not take. `nihongo` consequently arrived as literal ASCII
   with no composition, taking the field to 58 characters.

So the blocker is specific and measured: keyboard input reaches the WebView
fine, but another process's UI-thread input language cannot be switched from
outside, and without that switch there is no composition for the guards to be
tested against. Producing one needs a human to switch to the Japanese IME and
type, or an in-page harness dispatching real `compositionstart`/`compositionend`
events — which would test the handlers but not the WebView's own IME path.

What is verified instead: the guards are covered by unit tests, including one
asserting the concordance search does not fire on the Enter that commits a
candidate, and `useSpaceHotbox` is independently guarded on `isComposing` and
on focused text controls. Ordinary Space entry is verified natively. Native IME
composition itself remains unverified, and this record does not claim otherwise.

Closing the application flushed the pending junk draft to revision 5, which is
the documented pending-save-on-close behaviour working rather than a defect.
The fixture text was restored through the headless CLI at
`--expected-revision 5`, which also exercised the revision-checked adapter; the
segment is back to its prior text at revision 6 and `verify_roundtrip.py` still
passes.

## Replay-onto-master native verification at b2257b3

First native run from `integration/replay-onto-master`, which rebases the
migration line onto `origin/master`'s 259 commits. Shared stack pinned at
`bdade495` for both the npm package and the Rust plugin. Debug desktop build,
production frontend, isolated fixture throughout: `--db` pointed at
`artifacts/acceptance/scratch.db`, a separate WebView data directory, and a
three-segment JA→EN XLIFF created through the headless CLI. The personal
database was confirmed byte-identical (same mtime and size) before and after
every launch.

`--db` is honoured by the desktop shell for the first time in this run. It
previously had its own `initialize_database()` taking no override, so the flag
was silently ignored and the app opened the real user database; that is fixed
in 41ea9fa, which routes the shell through `core::init` like the headless
binary.

Verified:

- The shared shell renders with the full menu bar, including the Tools and View
  groups ported from the deleted `useCommands.ts` registry.
- A revision-checked edit end to end: typed a translation, confirmed it, and
  read the database back read-only. `segments.edit_revision` moved 0 → 1,
  `modified_by` is `desktop:local` — set by the adapter, not the caller — and
  the operation log holds one `edit_segment` row with `request_schema=1` and one
  `operation_changes` row recording `before=0 → after=1`.
- Confirm advanced to the next segment without crashing, and the grid showed
  the committed translation.
- Restarting restored the confirmed translation and its reviewed status.
- Compact layout at 1536x1152 physical (1024x768 logical): the segment grid
  shows its rows, source and target are both readable, and the action row is
  reachable by scrolling the workspace column.
- The status line reads `Ready · Segment 1 of 3 · reviewed · JA → EN · 1/3`.

Found and fixed during the run, each in b2257b3:

- The window host could not connect at all — `tools-frontend-host.exchange not
  allowed`. The capability file never granted the plugin's own permission.
  `match-plan` has the same gap; its detach was last verified at an older pin.
- The TM panel rendered twice, and the duplicate cost the workspace about 450px.
- The filter toolbar took 440px of a docked panel's height, squeezing the grid
  to its header row with Japanese source wrapping one character per line.
- The editor card, sized as a percentage of a height it could not fit into,
  clipped the translation itself mid-glyph and then the action row under it.
- The status line ran together as `ReadySegment 1 of 3 · draftJA → EN`.
- The native recovery banner's button was unstyled, because the shared
  stylesheet was imported inside the component that is unmounted exactly when
  that banner shows.

### Detach, return and guarded logout, verified at 88de992+

The panel overflow menu could not be driven from outside the process — four
approaches failed, recorded below — so the affordance was added where it should
have been anyway: `Move editor to a new window` and `Move TM matches to a new
window` are now commands in the action catalog, reachable from the Window menu
and from Cmd/Ctrl+K. The dock's own routes are a drag and an overflow menu item,
neither of which is keyboard-reachable, so this is a real gap closed rather than
a test hook.

Verified through that command, in order, in one session:

- Detach produced a second native window titled `Project workbench` carrying the
  editor and the same committed selection. The main window unmounted its editor
  and kept navigation and the tool panels.
- Return closed the child; the main window reacquired the editor with segment 1
  still selected and its translation intact.
- Detach again, then Log out from the main window's Account menu, was refused
  with `Secondary windows or pending transfers remain`. Both windows stayed
  alive — confirmed by enumerating the process's windows, not only visually.
- Returning the child, dismissing that error and logging out again succeeded and
  showed the login screen.

Two defects had to be fixed before any of it worked, both consequences of the
replay rather than of either branch alone:

- `flushDraft` was `saveSegment()`, which master reports as `false` when there
  is nothing to save. Read as a failed flush, that refused every panel move made
  from a saved editor — the normal case. A clean editor is a flushed one.
- `EditorView` loaded segments whenever the selection changed, and hydration
  calls `selectFile`. Every hydration attempt therefore started a load that
  replaced `currentSegment` and failed the next attempt; with four attempts and
  no convergence the detached window sat frozen on `Editor context changed
  during committed hydration` with only its Retry button reachable. The load
  moves to `useEditorWorkspaceData` at the window session, which does not load
  at all when a native host owns hydration. That hook is the migration line's,
  and this is exactly why it exists.

The four automation approaches that failed on the overflow menu, so the next run
need not rediscover them: targeted `WM_LBUTTONDOWN`/`WM_LBUTTONUP` to the
renderer (which does drive ordinary buttons, menu bar menus and list rows
correctly), the same after activating the window in case the popup was closing
on blur, UI Automation against the WebView (its DOM is not exposed), and UIA
with `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--force-renderer-accessibility`
(still not exposed). A full-desktop capture was tried to see whether the menu
renders outside the window bounds and was abandoned at once: it captured
unrelated windows belonging to the user, which is not acceptance evidence, and
it and its helper were deleted.

### Still unverified at this pin

Detach, return and guarded logout are covered above. What remains unverified is
native 200% zoom and real IME composition, for the reasons recorded earlier in
this document; nothing in this run changed either.

The overflow menu itself is still undriveable from outside the process, so the
dock's own drag and menu routes to detach remain unexercised — only the command
route is verified. Historical note on the attempts:
targeted `WM_LBUTTONDOWN`/`WM_LBUTTONUP` to the renderer (which does work for
ordinary clicks — it opened the project and drove the editor), the same against
the workspace panel's own menu button, UI Automation against the WebView (its
DOM is not exposed), and UI Automation with
`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--force-renderer-accessibility` (still
not exposed). A full-desktop capture was tried to see whether the menu opens
outside the window bounds and was abandoned immediately: it captured unrelated
windows belonging to the user, which is not acceptance evidence and was
deleted along with the helper.

So the position is: the host session now connects and the plugin permission is
granted, which is strictly further than this branch was before, but the
detach/return and guarded-logout paths themselves are unexercised here and this
record does not claim them. They need a human to open the panel menu, or an
in-app command that performs the detach without the menu.

Native 200% zoom and real IME composition remain unverified for the reasons
recorded earlier in this document; nothing in this run changed that.

Upstream at this pin: shared issues 25, 26, 27 and 29 remain open, plus 30 (the
permanent docking hint bar) and 31 (status slot renders its children with no
separators) filed during this run.
