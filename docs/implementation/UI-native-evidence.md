# Native UI evidence — 2026-09-06

This is partial acceptance evidence for A1/E1/E3, not a completed UI or competitive
audit. User explicitly prioritized adversarial UI quality and a Cmd/Ctrl+K palette.

The previous goal turn made progress through the reviewed A2 commit. This turn
found and corrected a product rendering defect, added command navigation, and
expanded the audit into real dialog and editor workflows.

## Observed rendering defect and correction

The actual Windows Tauri application used the isolated database
`artifacts/native-smoke/housecat.db`. Its effective style policy included both
`unsafe-inline` and a generated nonce. Chromium ignored `unsafe-inline` and rejected
Emotion style tags without the nonce. React still rendered content; an empty
accessibility snapshot did not establish an empty React tree.

Before correction, native measurements recorded a 388×388 search icon, a
1102.67×1102.67 empty-document illustration and 218.67×218.67 feature icons.
The screenshot showed black glyphs covering the page and displacing the intended
welcome content. Evidence: `artifacts/native-smoke/before-ui.{json,png}`.

`AppStyles` now supplies the Tauri-generated bootstrap style nonce to Emotion.
The policy remains enabled. Native remeasurement: search 18×18, illustration
64×64, feature icons 22×22; generated style tags matched the authorized nonce.
Evidence: `artifacts/native-smoke/after-ui.{json,png}`. This verifies that root
cause; it does not certify contrast and layout across every screen.

Native evidence was collected from a diagnostic build with an ephemeral
`TAURI_CONFIG` override adding a local WebView debugging port (9237), plus a
dedicated `WEBVIEW2_USER_DATA_FOLDER`. No debugging option was added to the product
configuration. Restore a normal build after the diagnostic pass before packaging.

## Actual interactions and newly exposed issues

- Native Ctrl+K opened the rendered palette; Enter on New project opened the
  actual project form with its name input focused. Captures:
  `command-palette.{json,png}` and `new-project.{json,png}` in the same artifact folder.
- Entered a project name, selected a fixture directory through the real Windows
  folder picker and created the project. Imported `input.xlf` through the real file
  picker. Database inspection confirmed both source segments existed.
- Import left the editor on “No segments found” and progress at zero. Selecting
  the file displayed both segments. Import completion selection/live progress is
  being repaired with an explicit regression.
- An external Windows source path became a bogus nested `?/B:/...` sidebar tree.
  Storage uses the full canonical locator for reimport; UI presentation is being
  repaired without silently replacing that locator. Coordinated storage/custody
  changes remain in the original B2/C1 scope.
- Typed “Bienvenue chez vous.” into the native target editor and used Ctrl+Enter.
  Direct read-only inspection found that target persisted with reviewed status.
  Restarting the same isolated database retained the French translation in the
  rendered editor. Export through the real Windows save picker produced two
  XLIFF units with the saved target intact. Native dialog paths use backslashes,
  for example `B:\housecat\.worktrees\match-plan\artifacts\native-smoke\output.xliff`.
  The picker closed and the returned output path was visible before Export was
  invoked. Parsed receipt: `artifacts/native-smoke/lifecycle-result.json`;
  output SHA-256 `1be5a92172cfa8ed337fd65837453244d115d8a9a5b3c82d4f18bf68a5b2e754`.
  This is plain two-unit lifecycle evidence from the intermediate build, not
  format-fidelity certification or acceptance of the final UI changes.
- The populated editor capture (`editor-selected.png`) exposed a cramped target
  editing area and excessive toolbar/panel space. Responsive density corrections
  are in progress; the original screenshot is retained as the baseline.
- Restart exposed stale project summaries despite persisted segments. The shared
  repository now has live summary aggregation for user-facing reads; the final
  rebuild must verify the dashboard counts.
- Adversarial review found that delayed statistics refresh could reload segments
  and discard next-row typing, and filtering could unmount the draft editor.
  Loading now depends on project/file identity; filtering retains the active
  draft and recovery controls. Four focused regressions cover these cases and
  real identity changes. Native verification remains pending.

## Verification and scope limits

Consolidated focused UI run: **34 tests passed across 6 files**; log
`artifacts/ui-focused-tests.log`. Covers nonce-bearing runtime style creation,
palette filtering/actions/guards, Header actions, real task-modal shells, shared
focus/Escape restoration, exactly-once confirmation, IME guards and shifted-arrow
navigation. Native CJK IME behavior, 200% zoom, screen readers and the entire
supported-platform matrix remain unverified.

The native captures predate the final Header cleanup, four real modal-shell
conversions, semantic Button changes, import completion and responsive editor
corrections. Rebuild and repeat affected native flows before accepting them.
Do not use the passing native icon measurement as proof of those later changes.

## Rebuilt native acceptance follow-up

The rebuilt diagnostic application opened the same fixture database and displayed
**2 segments, 50%** on the dashboard and **1 translated, 2 total** in the editor.
The sidebar displayed `External files` → `input.xlf`; the saved French target
remained visible. Native captures: `final-dashboard` and `final-editor-wide`.

The actual Windows window was resized using its owned process/window handle:
the WebView reported 1400×900 initially and 1024×768 afterward (no viewport
emulation). Target textarea heights were 153.48px and 136.21px respectively.
The compact view had no document horizontal overflow, kept the workbench visible,
and hid the dock until the TM rail button was clicked. Its dialog measured
384×736px inside the 1024×768 viewport, had focus inside, and closed with Escape.
Captures: `final-editor-compact` and `final-tools-drawer`.

Search with no matching results retained the target and the reset action; reset
returned both rows. Ctrl+K → type `settings` → Enter opened the actual Settings
dialog, with focus inside and its complete shell within the compact viewport
(672×567px). Captures: `final-palette-settings` and `final-settings`.

Visual inspection still found wasteful filter wrapping. A one-property flex
correction lets the filter group retain its intrinsic width; an explicitly
temporary live style preview reduced the compact toolbar to 83.80px and kept its
filters on one row. The same correction is now in SegmentGrid source and the
production build passes. `toolbar-layout-preview` is preview evidence, not a
capture of a rebuilt binary containing that last correction. Normal native
rebuild succeeded without the diagnostic override, and the full workspace run
passed all 392 tests (terminal exit 0). Broader accessibility/IME and import
autoselection acceptance remain outstanding.

Current full frontend verification: 59 tests across 17 files, TypeScript, lint and
production build passed. The subsequent single flex-property edit passed scoped
lint and another production build. Independent source review resolved both
draft-loss findings. These results do not certify the full MATCH_PLAN goal.
