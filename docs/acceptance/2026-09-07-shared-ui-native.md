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
