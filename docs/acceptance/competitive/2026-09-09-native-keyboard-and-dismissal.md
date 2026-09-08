# Native keyboard traversal and completed recovery dismissal

Product `e708d42`; root native build96329 exited0. Executable SHA-256:
`559F124952A3449547A805DF20978D15A320DE8FFE03544A33889A452C683115`.
Artifacts: `B:\housecat\artifacts\attack\native-editor-accessibility-01`.
This uses the same unmodified42-segment density source in an isolated profile.

Actual native mouse input opened the project, allowed recovery to complete,
and clicked Dismiss summary. The entire completed status banner disappears,
including the historical Undo paragraph and technical details. The1024 native
screenshot was visually inspected. Workspace top moves from63.656CSSpx to0;
complete row counts remain2 at1024x768 and3 at1400x900, each with one partial
row. Target and enabled Confirm are fully visible. This reclaims space but
still does not establish adequate density or rival parity.

The same bounded real-Tab diagnostic that previously failed after100 key pairs
now reaches row2 Add bookmark after40 pairs. The immediate sample precedes the
opacity transition; the subsequent `keyboard-forward-visible.json/png` confirms
both row2 controls visible at opacity0.6,32px square, with the complete row label
as their accessible description and a visible focus ring. No DOM focus assignment
or store shortcuts were used. After resizing to1400, actual Shift+Tab reaches
row1 status. Actual Enter opens its status menu with all five state choices,
rather than redirecting focus to the target editor. No state choice was clicked.
`accessibility-oracle.json` independently asserts the retained DOM evidence.
The fixture window subsequently closed normally.

Keyboard source235197be (integration3f4a45f) has23 author tests, typecheck/lint,
and independent source acceptance. Dismissal sourceb0bcf60 (integratione708d42)
has50 relevant tests across runs, typecheck/lint, and independent acceptance.
Its first integration test/typecheck attempt failed on an incorrect test import;
correcting that import produced the passing3-case integration rerun. Tests use
real stores, toolbar and palette helper with a mocked Undo endpoint, proving
dismissal does not mutate recovery/Undo state. Native exact Undo-after-dismiss
execution is not newly certified by this traversal fixture; previous ordinary
recovery Undo observations and the new integration tests retain their scopes.

Critical recovery phases, actual Windows IME, enlarged text/zoom, full panel
keyboard order, and all competitive metrics still need their declared coverage.

## Native exact Undo after full dismissal

A separate `undo` fixture copied the same untouched42-segment source. After
native project open, completed recovery and full summary dismissal, selecting
native-recovery.xlf enabled the exact Undo action. Native toolbar input created
Undo `a8b71f9b-1efb-4efa-81d7-074409750e10` against original operation
`a0000000-0000-4000-8000-000000000003`. `undo/undo-oracle.json` compares independent
SQLite snapshots: exactly one new operation, change and completed dispatch;
the receipt's before state equals the original applied after state, and its
after state restores the original target/status at revision9. All41 unrelated
segments and all prior receipt/journal/dispatch rows remain byte-equivalent,
including the original acknowledgement timestamp. The window closed normally.

The first oracle incorrectly required the entire dispatch table to remain
unchanged and failed because Undo correctly creates its own dispatch. The
corrected oracle requires exactly that one additional matching completed
dispatch. Its acknowledgement remains null in the final closed fixture; this
observation proves applied durable Undo, not new Undo acknowledgement. The
native palette route retains component/helper evidence rather than a new
native invocation in this case.

## Native command-palette Undo

The independent `palette-undo` case also uses the unchanged42-segment fixture.
After project recovery, full summary dismissal and native file selection,
actual Ctrl+K opens the palette. Clicking its uniquely observed text button
Undo propagation creates operation `38c6252f-3a39-493c-a45d-1d8381ef649b` against
the same recovered original. `palette-undo/undo-oracle.json` passes the exact
original before/after receipt comparison, revision9 restoration, one additional
operation/change/completed dispatch, and preservation of all41 unrelated segment
rows and all previous ledger rows. Native toolbar and palette routes therefore
both have real execution evidence after dismissal; no new acknowledgement claim
is made. The fixture closed normally. A console-only attempt to print Unicode
UI text under cp932 failed; reading the retained UTF-8 JSON and printing escaped
text corrected the diagnostic without affecting the app.
