# Native acceptance in progress, 2026-09-08

The integration custom-protocol Windows executable built successfully from the product code at62f7428 (documentation-only72c365f was committed during the build). SHA-256: `96e9c623307f7158acae3d814c67b0245a64a18e2939abd19edb9484a154d519`. It was copied to an isolated artifact directory before another worker acquired the Cargo target.

Runtime data and evidence: `B:\housecat\artifacts\attack\native-72c365f`. The app used explicit `--db ...\housecat.db` and its own `WEBVIEW2_USER_DATA_FOLDER`. Startup logs show schema migration to8 and initialization of that exact database; no personal database/profile was opened. A synthetic two-segment project was subsequently seeded into this fixture after closing the app; it is not an import-workflow acceptance claim.

Observed: the actual Windows app launches and renders the empty project surface, shared menus and command-search trigger. `launch-dpi-aware.png` is a PrintWindow capture tied to the fixture process's exact HWND. The capture script sets per-monitor thread DPI awareness before allocating the bitmap. An earlier DPI-unaware capture clipped the image; it is not evidence of product clipping. A window-region automation screenshot included an overlapping unrelated application and was discarded; it is not an acceptance artifact.

The current Windows accessibility snapshot does not expose useful document controls. Remote-debugging flags supplied through the process environment did not appear on the fixture WebView command line. A separate diagnostic configuration adds per-window additionalBrowserArgs for local CDP/accessibility inspection; its build is queued. Diagnostic instrumentation must be recorded distinctly from the original executable. No global browser profile or registry settings were modified.

Not yet observed: native narrative character/phase creation and restart persistence; actual IME candidate handling; Ctrl+K interaction; compact/scaled/theme editor matrix; detach/return after these changes. No native pass is inferred from component tests or successful compilation.
