# Native compact grid columns

Product `9622ce0`, corrected native build session74490 exited0. Executable
SHA-256 `CAE9F32EF5CC7EAB4419942C684D68DB4BDE208DF752D4223B994A280F1E9599`.
Artifacts: `B:\housecat\artifacts\attack\native-editor-columns-01`.

The unchanged 42-segment density source was copied to an isolated database.
Native project opening and summary dismissal used actual mouse input. At150%
Windows DPI, client1024x768 uses ID/status/match widths84/32/48; client1400x900
uses112/48/80. `geometry-oracle.json` checks every inspected row's header edge
alignment (maximum delta0) and absence of overlapping rows at both widths.
There are still2 complete +1 partial rows at1024 and3 complete +1 partial at1400.
Target editor and enabled Confirm are fully visible. The1024 screenshot was
visually inspected: the short target now fits one line; compact columns reclaim
76px of fixed column allocation. These observations do not establish adequate
density, full keyboard acceptance, or rival superiority.

The candidate's14 root focused layout/row tests passed before the marker change.
The marker correction has44 author focused tests, typecheck and lint passing.
The corrected native build includes both changes. Header/row geometry and
screenshots are retained in `columns-geometry-1024/1400.json/png`; basic viewport,
row and editor measurements in `columns-1024/1400.json/png`.

## Marker hit testing and correction to the source-review hypothesis

A second isolated fixture adds one synthetic comment note to idx0, leaving the
density comparison fixture untouched. Its provenance is in `markers`.
The setup initially used an invalid note type; it was corrected to the declared
`comment` enum before launch. Native inspection confirms pointer-events:none.

The source reviewer suspected a12px marker overlapping the compact32px button.
Actual native geometry in this56px row has marker y303.823..315.823 and button
y315.823..347.823: they abut without overlap. This fixture does not reproduce
the suspected interception. An initial diagnostic point2px from the button's
rectangular top/right edges lay outside its rounded shape and was correctly
rejected by the hit-test guard without clicking. A point6px inside both edges
hits the button and actual mouse input opens the status menu, including Draft,
Translated, Reviewed, Approved and Rejected. `marker-click-result.txt`,
`marker-click-ui.json`, and `marker-oracle.json` retain this evidence.
The pointer-events change remains a defensive decoration rule, not proof of a
reproduced native overlap bug. No status selection was committed. Both fixture
windows closed normally. The first oracle read used the Windows default encoding
and failed; explicitly reading UTF-8 then passed the retained menu assertion.

Native keyboard focus/reveal, populated match badges, QA-marker behavior and
broader adversarial layout/IME/zoom checks remain open.

## Populated badges and keyboard follow-up

The same executable was opened against `badges`, copied using SQLite backup
from the closed markers fixture with synthetic102% andMT metadata on rows1/2.
`badge-oracle.json` verifies both fit48px compact cells without overflow:
102% width36.25px, MT width41.719px. This is presentation evidence only.
No recovery summary appeared in this already acknowledged fixture; an attempted
Dismiss summary lookup correctly found zero buttons and performed no click.

`tab-to-row.mjs` sent up to100 actual Tab key pairs without direct DOM focus or
store mutation. It failed to reach the second row bookmark: `row-keyboard.json`
records focus alternating only between target textarea and Copy source button.
The global Tab branch in useKeyboardShortcuts intercepts standard navigation.
Native keyboard acceptance is therefore failed, not pending-with-no-evidence;
a separate correction is assigned. The diagnostic deliberately stopped after
the bounded100-event traversal and did not activate any control.
