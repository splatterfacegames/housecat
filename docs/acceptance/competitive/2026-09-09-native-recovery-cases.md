# Native pending, applied, and rejected restart recovery

Product executable `acf7bff`, SHA-256
`C8076BD8C1FB614839683675DA7816C4C210A3450DE1754F98306495CCACD236`.
The corrected fixture generator is integrated as `605754c`; its root run exited0
and verifies normal file-backed initialization and exported database reopen.
Fixtures and immutable core-derived expectations:
`B:\housecat\artifacts\attack\native-recovery-fixtures-02`.
Native working copies and observations:
`B:\housecat\artifacts\attack\native-recovery-runtime-01`.

Root launched a separate copied DB/profile for each case, opened its project by
observed native mouse input, inspected the resulting recovery summary and Ready
editor, and ran the read-only `verify_recovered.py` oracle against the immutable
manifest. That oracle compares exact requests, operation identities, receipts,
journal and committed segment rows; only newly generated timestamps may differ
from fixture clocks and must be valid. All three cases passed:

- `pending-grid-02`: durable operation
  `a0000000-0000-4000-8000-000000000001` resumed, applied one target change and was
  acknowledged. Root then selected `native-recovery.xlf`, enabling Undo for its
  exact file scope, and clicked persistent Undo. New operation
  `433d3139-6034-4fbc-a395-33a645d778f6` links the recovered original; its before
  equals the original after and it restores all editable fields with revision9.
  Independent `undo-oracle.json` passed. Undo was correctly unavailable in the
  initially different project-wide scope.
- `completed-applied-02`: operation ending `0003` remained exactly the completed
  applied receipt and was acknowledged. No duplicate application occurred.
- `completed-rejected-02`: operation ending `0005` displayed the core's empty
  batch rejection, was acknowledged, and left the editor Ready. It was not
  misclassified as malformed data or left permanently blocked.

Each case retains `initial-dom.json` where collected, `recovered-dom.json`, and
`oracle.json`; pending-grid additionally has captured layout and Undo evidence.
Native processes92424 and93924 were closed normally with exit observed before
the next case. Last process96748 uses completed-rejected-02; revalidate identity
before reuse. The original failed version1 working copy is preserved separately
and supplies no positive evidence.

These observations cover ordinary successful restart convergence and exact
recovered grid Undo. Native lost-response retry, concurrent/late-owner races,
unsupported/malformed blocking, accessibility/IME and all recovery presentation
states remain open. The compact recovery-summary correction is a separate lane.
No competitor parity or complete ATTACK_PLAN claim is made.
