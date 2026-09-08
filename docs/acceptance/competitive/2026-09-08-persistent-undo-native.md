# Persistent propagation undo: native workflow evidence

Product revision `0aa9af8`; diagnostic executable SHA-256
`52927091BFB9C921A31BAFF93DBDDB6D3094C3E0C43DCDAD8589DB03EB366542`.
Root build process 14686 exited 0 after frontend and native builds. Diagnostic
CDP port 9446/accessibility flags are separate from shipping configuration.

Evidence: `B:\housecat\artifacts\attack\native-undo-0aa9af8`. A newly copied
synthetic database contains two donor groups and blank recipients, with its own
WebView profile. The previous ownership fixture process 17204 closed normally
and exited before this fixture launched. Process 53764 opened the explicit new
database; recorded process identities must be revalidated before reuse.

Root used native mouse/key/text input, not backend invocation, for these jobs:

1. Open the fixture project and propagate both groups. Wait twelve seconds and
   verify the success toast is absent while the persistent **Undo propagation**
   toolbar control remains. Click that control: both recipients return to blank
   draft targets and the UI reports propagation undone.
2. Propagate again. Open the command palette, confirm it is visible, enter
   **Undo propagation**, select the result with ArrowDown and activate Enter.
   The palette closes and both recipients return to blank drafts again.

The initial second-job search click/text sequence did not produce an observed
open palette; `palette-filtered-dom.json` preserves that attempt. Root reopened
and observed the palette before input. The successful sequence is recorded in
`palette-confirmed-filtered-dom.json` and `palette-undone-dom.json`. No result
is inferred from the unobserved first sequence.

Read-only SQLite output is retained in `undo-database-evidence.json`.
Independent `verify_undo.py` checks both persisted grid/undo pairs, exact
original-operation links, unchanged donors, and exact reversal of target,
status, lock, stage, notes, match and voice fields. Undo before snapshots equal
the original after snapshots; each undo increments revision once. The two
recipients finish at revision 4 after two propagation/undo cycles; donors stay
at revision 0. All checks passed in `undo-oracle-results.json`.

This closes the observed toast-expiry access gap for ordinary successful native
undo through toolbar and palette. Native uncertain-undo retry, stale-control
races, restart recovery, IME, accessibility interaction and compact-layout
acceptance remain open. The component/store suites cover additional cases but
do not substitute for those native observations.
