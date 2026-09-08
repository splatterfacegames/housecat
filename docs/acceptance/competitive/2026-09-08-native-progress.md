# Native acceptance in progress, 2026-09-08

The integration custom-protocol Windows executable built successfully from the product code at62f7428 (documentation-only72c365f was committed during the build). SHA-256: `96e9c623307f7158acae3d814c67b0245a64a18e2939abd19edb9484a154d519`. It was copied to an isolated artifact directory before another worker acquired the Cargo target.

Runtime data and evidence: `B:\housecat\artifacts\attack\native-72c365f`. The app used explicit `--db ...\housecat.db` and its own `WEBVIEW2_USER_DATA_FOLDER`. Startup logs show schema migration to8 and initialization of that exact database; no personal database/profile was opened. A synthetic two-segment project was subsequently seeded into this fixture after closing the app; it is not an import-workflow acceptance claim.

Observed: the actual Windows app launches and renders the empty project surface, shared menus and command-search trigger. `launch-dpi-aware.png` is a PrintWindow capture tied to the fixture process's exact HWND. The capture script sets per-monitor thread DPI awareness before allocating the bitmap. An earlier DPI-unaware capture clipped the image; it is not evidence of product clipping. A window-region automation screenshot included an overlapping unrelated application and was discarded; it is not an acceptance artifact.

The current Windows accessibility snapshot does not expose useful document controls. Remote-debugging flags supplied through the process environment did not appear on the fixture WebView command line. A separate diagnostic configuration adds per-window additionalBrowserArgs for local CDP/accessibility inspection; its build is queued. Diagnostic instrumentation must be recorded distinctly from the original executable. No global browser profile or registry settings were modified.

Not yet observed: native narrative character/phase creation and restart persistence; actual IME candidate handling; Ctrl+K interaction; compact/scaled/theme editor matrix; detach/return after these changes. No native pass is inferred from component tests or successful compilation.

## Instrumented native workflow observation

Diagnostic build at cfb2381 completed. SHA256: `A66F4A8A391A407D63FB522DD0A7D5AF9B8A5813835174DE65B937D823DE3FD1`. Per-window additionalBrowserArgs enables local CDP port9444 and renderer accessibility; this is not shipping configuration. A separate webview-diagnostic profile and the isolated fixture database were used. Native WebView URL is http://tauri.localhost/, viewport1400x900 CSS, devicePixelRatio1.5. UI actions used CDP mouse/key/text input; no backend invoke was substituted for the workflow.

Observed sequence: open Attack native acceptance from Projects; Characters -> Narrative voices; create key native/acceptance-miyako/name Acceptance Miyako; create phase act1-native/name Act 1 native acceptance. Native UI displayed both. Read-only SQLite confirmed one character, one phase and one project-character link. CloseMainWindow returned true and process exit was observed; restart same executable/database/profile, open project and Narrative voices, reselect character: persisted phase displayed again. Evidence: voice-reopened-dom.json and voice-reopened-diagnostic.png in the artifact directory. Original diagnostic process8040 and reopened125432 are fixture-only.

Ctrl+K opened the native palette, search glossary filtered commands, ArrowDown selected the first result and Enter activated Terminology. Enter before arrow selection leaves it open by the shared library's explicit contract; this is not a failing command-dispatch claim.

Adversarial editor screenshot editor-diagnostic.png showed bottom target actions outside the visible area and a three-row toolbar. L11 source review traced intrinsic active-card sizing/fixed search width and is implementing L11-04. Tool-tab scrolling is intentional shared behavior; accessibility/interaction quality still requires the matrix.

A separate confirmed native defect: bootstrap style had a nonce and live sheet, but no ID; injected shared token style had empty nonce and sheet=null. Computed --atelier-color-accent, --atelier-space-2 and --atelier-color-border were empty. The existing lookup required housecat-bootstrap-style. a48a763 adds that ID;9b8f668 mounts root theme tokens for portals/recovery and fixes Tailwind4 setup. Before the CSS correction basis-40/basis-44 were absent and character fields were about99px wide; afterward the built stylesheet includes these rules and spacing tokens. Updated executable verification is pending. Original screenshots remain before-fix evidence.

Still required: corrected-build light/dark/native rendering, compact viewport matrix, actual Windows IME candidate input, handoff/docking recovery, richer voice workflows, supported OS/installer and external CAT acceptance. No broad pass follows from these narrow observations.

## Corrected theme and compact build observations

The themed diagnostic executable at9b8f668 has SHA256 `1CC294DABB122BE3ECAD4FD4CC69DFB235279CCBEEEEEAB4AA9B178E3CBA068A`. Native DOM showed all three style elements carrying the same bootstrap nonce with live CSSStyleSheet objects. Root and shell both had dark accent#58a6ff and spacing8px. Saving Light through Settings switched root/shell to accent#0052cc and surface#ffffff; styles remained authorized. Character input widths became236.7px, and visible input/button backgrounds were defined. settings-light-themed.png is the valid restored-window light capture; an earlier minimized-window capture was replaced, not counted as rendering evidence.

Compact executable built from production7ad3d36 (review-only f4fd442 and docs9c74c65 do not alter product code). SHA256 `AC8050F48D2DC877ED463FD81BAE7A1B3EC16AC77634DD0782F1B09E9F6ED6C3`. It includes L11 initial density allocation9dd3e83, character label spacinge0c729b, and dock-owned sidebar width7ad3d36. The full default frontend suite and build passed before native compilation; independent batch review tests are separately configured and remain deliberately failing against the rejected store slice.

At1400x900 CSS/DPR1.5, editor-compact.png shows two complete fixture rows, a two-row toolbar, and the complete target footer. Confirm rect y817.219..848.115 is visible and its center hit-tests to that actual button. Navigation content clientWidth=scrollWidth236, sidebar219/219, workspace827/827 and whole dock1400/1400: the prior navigation horizontal overflow is gone. At1280x800, editor-compact-1280.png again shows both fixture rows and visible Confirm y717.219..748.115 with successful center hit-test.

At1024x720, editor-compact-1024.png shows Confirm y637.219..668.115, still hit-testable and no horizontal dock/navigation overflow. However the toolbar expands to three rows and the grid cannot show even one complete multiline first row. This fails narrow-window usability and is assigned back to L11 for a two-row narrow toolbar correction. No full compact matrix pass is claimed. Window sizes were set through the fixture HWND only, deriving physical size from GetDpiForWindow=144 and client/frame extents; CDP confirmed actual CSS viewport sizes.

At that checkpoint fixture process107256 ran the compact executable at1280x800 in Light. It has since been closed and replaced by the narrow build below. Actual Windows IME, enlarged-font content, large-project performance and the remaining native acceptance matrix are still open.

## Narrow viewport correction and palette regression

Narrow executable production baseline ed9f0af includes toolbar correction8b14f91. SHA256: `346055D121C66B86D9E8F68EF12BBD60AF513E730FA4F2E21FAF5683817BA4C7`. It predates the integrated dialog store and SDL production series; those features are not covered by this executable's observations.

At1024x720 CSS pixels/DPR1.5 in Light, both horizontal and vertical source/target arrangements show a two-row toolbar, one complete two-line fixture row, and the whole Confirm footer. In the vertical arrangement Confirm bounds were x651.167/y637.219/width93.5/height30.896, bottom668.115, with its center hit-test resolving to the control. Navigation clientWidth equaled scrollWidth; the overall dock did not horizontally overflow. The second fixture row requires grid scrolling at this size. Valid PrintWindow captures: editor-narrow-1024.png and editor-narrow-vertical-1024.png. The earlier editor-horizontal-1280.png contains a palette overlay and is not orientation acceptance evidence.

Native palette testing exposed a shared defect: ArrowDown selects a result, then an unrelated workspace render recreates the action array and clears selection, so delayed Enter does not activate it. Shared PR33 fixes selection reconciliation by stable enabled action IDs and invokes the latest callback. It merged after all CI passed; HouseCat adopted merge2f7f0aed in ba860a9. Native verification of the updated executable remains pending. The earlier successful immediate command activation did not cover this delay regression.

## Adopted palette native verification

Updated custom-protocol diagnostic executable built at product07b3534 (status-only52cde5e during build), SHA256 `FA81C89211D134F3F3AEC33827B7742EA40C206E434EEF7E20CF209D4C90EFB9`, copied as housecat-palette.exe. Prior fixture process124860 closed normally and exited; new fixture process95544 opened the same explicit isolated DB/profile. Root drove Ctrl+K, glossary, ArrowDown, paused, then Enter: Terminology became active and the palette closed.

Stronger repeat: selected Show glossary panel at1400x900, resized the native window to1024x720, and inspected after18.475 seconds. The same result remained aria-selected=true; Enter closed the palette and displayed No terms found in the visible Terminology panel. Evidence: palette-resize-selected.json, palette-resize-activated.json and visually inspected PrintWindow palette-adopted-1024.png under the fixture artifact directory. This verifies the original native selection-reset symptom across delay and resize, within this command/fixture scope. The strict SDL database projection regression is still failing and is not waived by this native build.
