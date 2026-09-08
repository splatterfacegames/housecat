# Native recovery of existing propagation/undo history

Product `acf7bff`; executable SHA-256
`C8076BD8C1FB614839683675DA7816C4C210A3450DE1754F98306495CCACD236`.
Build session58683 exited0 (native41.47s). Integrated typecheck and 316 focused
frontend tests passed before this build. Diagnostic flags remain separate from
shipping configuration.

Artifacts: `B:\housecat\artifacts\attack\native-recovery-runtime-01`.
The first pending-grid fixture failed before the UI: its in-memory-generated DB
reported schema1 and failed normal startup migrations to9. Process108988 exited;
its working copy and logs remain preserved. Original generated fixture files
were not altered. Generator correction to normal file-backed initialization is
assigned; that attempt supplies no pending-recovery evidence.

Root then made an online SQLite backup of the earlier native compact test DB
into `historical-undo`, launched the new recovery executable with a separate
WebView profile (process25816), and opened the project by observed native mouse
input. The DB already contained the two propagation/undo pairs created through
native controls during the prior acceptance session. All four dispatches were
unacknowledged before restart.

The UI displayed four recovered applied operations and real acknowledgement
timestamps, identified the latest propagation as already undone, and rendered
the editor Ready. `historical-undo/opened-dom.json` records those observations.
A read-only independent SQLite comparison with the immutable prior DB found
all segment rows, operation rows/receipts and journal entries exactly unchanged.
The four dispatches changed only acknowledged_at from null to nonnull. Results
are in `historical-undo/independent-recovery-oracle.json`.

The screenshot `historical-recovery-1400.png` was visually inspected. Recovery
works for this completed history, but the banner exposes excessive technical
IDs/timestamps and consumes editor space. A compact outcome summary with
expandable bounded details is assigned. This report does not certify pending
resume, rejected-operation recovery, uncertain responses, owner-transfer races,
all recovery layout states, or rival parity. Revalidate process identity before
reusing the diagnostic runtime.
