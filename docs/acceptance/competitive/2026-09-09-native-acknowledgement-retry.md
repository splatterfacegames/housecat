# Native acknowledgement storage failure and Retry

Product executable `acf7bff`, SHA-256
`C8076BD8C1FB614839683675DA7816C4C210A3450DE1754F98306495CCACD236`.
Working case: `B:\housecat\artifacts\attack\native-recovery-runtime-01\completed-applied-ack-failure`.
The immutable baseline is `native-recovery-fixtures-02\completed-applied.sqlite`.

Before opening the fixture project, root installed a diagnostic SQLite trigger
on this disposable working database only. `diagnostic_fail_ack` aborts updates
of `operation_dispatches.acknowledged_at` with the message
`diagnostic acknowledgement storage failure`. Project opening used observed
native mouse input; no editor state or operation receipt was injected.

The native app displayed the database failure and Retry batch recovery.
`blocked-dom.json` retains this observation. An independent SQLite comparison
found all rows in `segments`, `operations`, `operation_changes`, and
`operation_dispatches` exactly equal to the original fixture, including the
null acknowledgement. See `blocked-database-oracle.json`.

Root removed only the diagnostic trigger, then clicked the observed Retry
button. `recovered-dom.json` records recovery and `retry-oracle.json` passes the
read-only `verify_recovered.py` oracle: exact receipt, operation identity,
requests, journal and committed rows, with a valid new acknowledgement timestamp.
There was no repeated application of the already completed operation.

This proves native recovery from an acknowledgement storage failure. It does
not prove recovery from a response lost after a successful acknowledgement.
An earlier attempt in `pending-grid-lost-ack` could not replace the immutable
Tauri invocation property; its diagnostic counters remained zero. That attempt
supplies no lost-response evidence. A later fetch wrapper in
`completed-applied-lost-response` installed successfully but intercepted zero
acknowledgements; that run also supplies no lost-response evidence. Its native
process83932 was closed normally. A transport-path investigation is assigned.
Native input suppression under this failure
was not independently exercised in this run. The underlying editor footer still
said Ready while the recovery banner reported failure; overall readiness copy
needs to reflect the recovery gate.

The compact status implementation `9f92c1e` passed root typechecking and seven
focused tests, but is not the executable used here. Independent review found
its blocked technical disclosure was denied by App's freeze guard; correction
and native presentation verification remain required.
