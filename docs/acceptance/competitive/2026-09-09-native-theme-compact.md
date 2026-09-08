# Native theme correction and compact layout findings

Product revision `74cc62a`, including theme correction `b103e1b`.
Diagnostic executable SHA-256:
`32ACD9D7304AC1C37E5333D51B449FAA4618C643343A65D8BF68D133D68F3448`.
Frontend and native build session 13377 exited 0. Diagnostic CDP/accessibility
configuration is separate from shipping configuration.

Artifacts: `B:\housecat\artifacts\attack\native-theme-74cc62a`.
The database is an online SQLite backup of the prior synthetic Undo fixture;
it is not personal data or evidence of import acceptance. Prior process 53764
was identity-checked and closed normally, with exit observed. New process
67696 uses the copied database and a separate WebView profile. Revalidate
process identity before reusing this diagnostic session.

Root opened the project through observed native mouse input, captured and
visually inspected WebView screenshots at 1400x900 and 1024x768 CSS pixels,
DPR 1.5. Native window resizing used an executable identity guard. The theme
now matches across shared chrome, navigation, editor and tool panels. The
minimum-size capture reports document theme light and no dark class. This
verifies the observed fresh-profile mismatch correction, not all theme
preview/system-change interactions.

At both sizes, Propagate, Undo and Confirm geometry remains inside the visible
editor and their centers hit the intended controls. Undo is correctly disabled
after the prior successful Undo workflows. The toolbar wraps at 1024 and the
footer remains visible; document scroll width equals viewport width. This is
limited layout evidence, not full keyboard, IME or accessibility acceptance.

Adversarial findings remain:

- At width 1024, the shared Search commands button spans x847.25 to x1037.25,
  beyond the viewport edge. Its Ctrl K hint reaches x1030.25. The screenshot
  and `header-1024.json` establish clipping despite no document overflow.
  A reusable responsive WorkspaceShell header correction is assigned in the
  shared frontend library; it must preserve access to all menus and commands.
- Navigation icon/gap/padding costs cause Translation Memory, Version Control
  and Project settings to wrap into tall rows at the narrow dock width. A
  bounded Sidebar correction is assigned with explicit icon sizes, compact
  spacing, full accessible labels and preserved navigation actions.

The screenshot exposes only two visible grid rows at minimum size with the
expanded segment editor. Improving information density and testing longer
content remain open; fitting the three measured controls does not certify the
whole compact layout.
