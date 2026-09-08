# Native recovery close and editor density follow-up

Tested product: `fea82c3`. Native executable SHA-256:
`51B6F2AFFA26112AC93EEB38EAD2F0FF8301D73C7586DDE11F1724E7169800D8`.
Root native build session 92143 exited successfully. These are synthetic native
acceptance observations, not competitive parity measurements.

## Recovery close

Artifacts: `B:\housecat\artifacts\attack\native-recovery-close-01`.

The unsupported-operation fixture opened through native input and displayed
blocked recovery. Normal window close succeeded without forced termination.
`unsupported/close-oracle.json` verifies exact segments, operations,
operation_changes and operation_dispatches remained unchanged.

In `ack-inflight`, a diagnostic callback wrapper held one real acknowledgement
success after its database commit. Normal OS close was accepted but the window
remained alive during a 2-second observation. Releasing the original callback
allowed normal exit. `held-state.json`, `held-close-result.json`,
`released-state.json`, `released-close-result.json` and `close-oracle.json`
record the sequence. All four committed tables, including the actual
acknowledgement timestamp, remained unchanged across release and close.
This tests a held callback, not a physical network outage or direct inspection
of the backend host registry. Dirty-save failure, child-window failure and
uncertain direct-write close cases retain unit/source evidence only here.

## Editor allocation and row measurement

Artifacts: `B:\housecat\artifacts\attack\native-editor-density-01`.
The same 42-segment fixture and initial selected row were used before and after,
with the recovery summary dismissed and historical Undo notice still visible.
The baseline report records fixture provenance and the earlier executable.
Measurements intersect rows with all clipping ancestors at 150% Windows DPI.

| CSS client | Before complete/partial rows | After complete/partial rows |
| --- | --- | --- |
| 1024 x 768 | 0 / 1 | 2 / 1 |
| 1400 x 900 | 2 / 1 | 3 / 1 |

`after-1024.json/png` and `after-1400.json/png` retain measurements and screenshots.
Previously overlapping rendered rows no longer overlap in these observations.
Target and enabled Confirm remain fully visible. The 1024 screenshot was
visually inspected. Two complete rows is still insufficient evidence of an
adequately dense editor; compact grid columns are a separate pending change.

Native View-menu orientation switching gives a horizontal editor at 1400;
resizing to 1024 automatically stacks it while retaining the preference.
A selected long-source row can still occupy the entire visible grid: that case
has zero complete rows and one partial row. Empty-target Confirm is visible and
disabled until target content is entered.

Actual mouse/keyboard entry inserted a long synthetic draft. The independently
checked `draft-resize-oracle.json` passes exact textarea-normalized text
retention (1342 characters), focus and caret retention from stacked 1024 to
horizontal 1400. Text overflows internally at both sizes and Confirm remains
fully visible. This is text-state/overflow evidence, not a claim that scrolling
was exercised or that on-disk CRLF bytes equal the textarea's normalized LF.

Compact-column native verification, wider adversarial accessibility/IME/zoom
coverage, and competitive measurements remain open.
