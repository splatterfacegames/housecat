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
