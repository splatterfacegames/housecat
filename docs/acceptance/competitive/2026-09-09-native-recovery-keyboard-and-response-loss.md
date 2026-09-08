# Native recovery keyboard and withheld acknowledgement response

Product `4668613`, executable SHA-256
`18DEB80071FD3DEC2A1E74CC9D668FBE46C4416AAABF948A65B3CA096B4ACAE7`.
Root locked/offline diagnostic build21408 exited0 (frontend8.68s, native13.77s).
Artifacts: `B:\housecat\artifacts\attack\native-recovery-compact-02`.
The executable uses an isolated database/profile and diagnostic CDP port9446;
no production source instrumentation was added.

## Unsupported and malformed dispatch refusal

`unsupported-pending` changed only a core-generated pending dispatch's schema
column. Core correctly rejected the resulting column/request disagreement as
malformed. Its independent `malformed-oracle.json` confirms the segment,
operation, journal and dispatch rows stayed exact. This is malformed-data
evidence, despite the historical fixture directory name.

`unsupported-canonical` changed that schema in both column and canonical
request, recalculating its exact SHA-256. It represents unknown future schema
2, without claiming to implement schema-2 semantics. On native `d2b69f4`, it
reported unsupported recovery; Retry preserved all rows and pending state.
`unsupported-final` repeats this on `4668613` at1024x768. Actual CDP input:

- Tab moves from Retry to the native details summary.
- Enter opens the disclosure containing exact operation ID, kind and schema.
- Ctrl+K on that summary opens no command palette.
- The editor target and mutation controls remain within the inert workspace.
- The footer says Batch recovery blocked; document width equals viewport width.
- Independent `blocked-oracle.json` confirms no segment, operation, journal or
  dispatch changes after interaction. No acknowledgement is fabricated.

`unsupported-final-1024.png` was visually inspected. Earlier Enter input without
its normal carriage-return text did not activate the summary; supplying a
complete native Enter event resolves this harness issue. This is not evidence
of a product activation failure. Concurrent project-transition coverage is
source/test evidence, not an independently scheduled native race in this run.

## Withheld successful acknowledgement response

`lost-ack-response` starts from immutable core fixture
`native-recovery-fixtures-02\completed-applied.sqlite`, operation
`a0000000-0000-4000-8000-000000000003`. Root installed the reviewed diagnostic
`native-recovery-lost-ack-design-01\install-callback-boundary-withhold.mjs`
before opening the project through native mouse input.

The diagnostic operates at Tauri's callback delivery boundary. It recognizes
only the expected real acknowledgement result and operation identity, withholds
one success callback, and delivers a diagnostic error through that invocation's
actual error callback. Sliding registration adjacency preserves invoke pairing
when standalone callbacks occur first; its isolated regression passed. No store,
request, receipt, database state, or native authorization binding is replaced.
This simulates a lost success response with an explicit transport error; it is
not a physical network disconnect or an indefinite silent timeout.

`blocked-transport.json` proves one matching native success, one withheld
response, one diagnostic error delivery, zero routing faults, and disarmed state.
The UI reports recovery blocked. At that point `blocked-committed-oracle.json`
already passes the independent exact-ledger/current-row recovery oracle,
including a real durable acknowledgement timestamp.

Root clicked Retry. The app converged to Ready while retaining the recovered
notice with an unavailable response timestamp. `retry-unchanged-oracle.json`
compares every segment, operation, journal and dispatch row to the committed
pre-Retry snapshot: all remain exactly unchanged, including the actual stored
acknowledgement time. `recovered-transport.json` still reports exactly one drop
and zero routing faults. Root subsequently opened the fixture file normally
and exercised Ctrl+K; the ready command palette opens.

## Findings still being corrected

- The ready summary counts returned timestamps as acknowledgements and says
  0 acknowledged in this lost-response case. The durable state is correct;
  aggregate copy must count acknowledged notices separately from known clocks.
- The unsupported lead repeats a raw operation ID already in details, and a
  separate Synchronizing workspace line remains visible while blocked.
  Presentation corrections are assigned.
- A normal close while recovery is blocked was refused with a generic draft-save
  error despite no user draft. The source path shares handoff's recovery guard;
  a close-only settlement correction is assigned with ownership/in-flight checks.
  Blocked fixture processes35248,41320,87572 were terminated only after exact
  diagnostic executable identity checks; their evidence databases are retained.

These observations are scoped native recovery evidence. They do not certify
all interruption/ownership races, accessibility/IME, full information density,
format delivery, or any rival parity. The active goal remains ATTACK_PLAN.md.
