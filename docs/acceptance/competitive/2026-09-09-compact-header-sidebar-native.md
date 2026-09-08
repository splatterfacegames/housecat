# Compact header and sidebar: native verification

Product `8c5d8f3`, shared frontend/host revision
`9b0014cd9a37fc8fbe676e24044e3a112def4153` (merged upstream PR #35).
Executable SHA-256:
`6E2D2F072B40A35FF26750D392A49C689D3C9AB980FF848A60C7262E67D3BDAA`.
Frontend/native build session 18478 exited 0; native build took 1m47s.
Shared candidate passed independent source review, 43 focused tests, typecheck
and all four CI jobs before merge. Sidebar root typecheck and lint passed.

Artifacts: `B:\housecat\artifacts\attack\native-compact-library`.
Synthetic DB copied with SQLite online backup from the preceding theme fixture.
Process 67696 was identity-checked and closed normally, with exit observed.
New diagnostic process 128480 uses its own copied DB and WebView profile.
Revalidate process identity before reuse. CDP/accessibility settings are
separate from shipping configuration.

Root opened the fixture project through observed native mouse input. At
1024x768 CSS pixels (DPR1.5), the command button spans x822..1012, fully inside
the viewport. All six sidebar navigation rows are 40px tall; labels remain on
one line and retain full accessible names/tooltips. The editor's Propagate,
Undo and Confirm controls remain visible and center-hit their intended buttons.

Root resized 1024x768 -> 1400x900 -> 1024x768 and captured each state. Document
width matches each viewport. The rightmost Help menu opens at x649.78..829.78
and fits the smaller window. Clicking Search commands after the resize cycle
opens the palette visibly within the window; its list scrolls inside the panel.
Screenshots `compact-1024.png` and `compact-palette-1024.png` were visually
inspected. Geometry and the Help popup are retained in the adjacent JSON files.

This verifies the observed header clipping and sidebar wrapping corrections
on Windows at the supported minimum size. It does not certify all menus,
nested submenu collision behavior, custom layouts, translated UI labels,
keyboard-only/IME/accessibility workflows, other platforms, or rival parity.
Only two grid rows are visible with the expanded editor at minimum size;
further information-density work remains open.
