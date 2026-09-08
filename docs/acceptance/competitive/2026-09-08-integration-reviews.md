# Independent integration reviews, 2026-09-08

This supplements the original-source baseline. Source review, mocked frontend
execution, implementer-reported Rust execution, native interaction and external
consumer acceptance are separate evidence classes. No whole lane is certified
by this report. L15 made no production edits and ran no Cargo commands.

## L04: initial TMX delivery

Reviewed the integration service, repository snapshot, temporary-file promotion
and desktop adapters. The original findings were mixed-language header reversal,
regional-language pair loss, silently discarded unknown portable metadata, and
defaulting corrupt stored metadata during export. The reviewed corrections use
`*all*` for mixed source languages, exact regional language identity, strict
portable metadata decoding and strict snapshot row decoding. Parser correction
`41a800f5ccb12db848c727fb0b6daed13f393550` was inspected separately.

The service source supports complete snapshot selection, governed master-TM
policy, staged output replacement and one transactional import. Desktop adapters
now delegate to that service. Tests inspected include reverse/regional language
roundtrip, corrupt/unknown metadata refusal, late SQL failure, and 100,001-unit
export/reimport with content/language-set and unique-ID comparison. The large test
was still running when the initial source approval was sent; its outcome must be
taken from the executor's final record, not inferred here.

Acceptable as an initial delivery after its required tests pass. Native and MCP
invocation, independent external TMX consumers, same-text/context/voice matching,
concurrent snapshot behavior, regular-file mid-write/sync failures and performance
remain gates. A trigger failing on imported row two demonstrates rollback but
does not distinguish the former 500-row chunk commit behavior; a failure after
row 500 strengthens that acceptance evidence.

## Shared segment projection

Source review of `8d5bbd5a2a836028327315ff36ac687bc7d897a4` accepts its narrow
projection change. Desktop import/reimport/export use the same helpers as the
headless import/export path; MCP imports call `parsed_to_segments` and exports
call `segments_to_parsed_file`. Client state takes precedence over the legacy
property fallback, notes retain order/content, and the raw speaker is preserved.
Internal workflow status is not synthesized as a client format state.

This supersedes the baseline's current CLI/MCP state-and-note projection loss.
It does not certify full file preservation: the shared whole-file constructor
still emits absent source/target languages, and typed client locks, source epoch,
format templates and external-consumer fidelity need their own acceptance.
Rust tests were queued when reviewed.

## L12: narrative character and phase restoration

Reviewed `412e474d61cab9d8bf121ff4c68b5893c798f97b`,
`67c61751c3bba1b365ff2a2027cc047f13ad961c` and correction
`36b59e2f9de16e4d0373cd6cd1bdb69228efb646` against L12-02.
The six wrapper signatures, shared controls and separation from current payload
cards are acceptable at source level. Correction addresses the initially found
silent create failures, duplicate/unavailable boundary loads, direct stale-read
overwrite, forgotten failed-link recovery and foreign-character default phases.
Recovery keeps the original project's created global record and retries linking
without a duplicate create. Core phase-ownership validation is source reviewed;
its Rust test and central registration/native restart remain separate gates.

Independent command in `attack-l12`:

```text
npm test -- src/stores/voiceStore.test.ts src/components/characters/VoiceLibraryView.test.tsx src/lib/voiceApi.test.ts --maxWorkers=1
```

Observed exit 0: 21 tests, three files. These mocks do not prove native invokes.
Two additional deferred-response tests against the committed store both failed:

1. Begin initial character load with an existing linked character, create/link a
   new character before the load resolves, then return the existing list. The
   store contains only the new character; mutation invalidation discards the
   existing list without a replacement refresh.
2. Successfully create a phase, hold its `listPhases` refresh, successfully create
   an unrelated character, then resolve the phase refresh. The global mutation
   generation discards the committed phase; its character's phase list is absent.

Both are available through the current UI because character and phase creation
can overlap and creation is allowed during the initial load. These are unresolved
at `36b59e2`, despite the 21-test pass.

A further source finding: local project generation changes only when a mounted
Narrative voices view observes a different project ID. Closing/reopening A, or
switching A/B/A while another view is active, leaves it unchanged. A pending old
completion can therefore publish into a later A session. The existing project
store's session token is the appropriate authority. L00 owns the escalated
correction; L12 was paused after its bounded correction cycle. A successful phase
create followed by a failed refresh should also retain the known durable phase
and distinguish refresh recovery from retrying creation.

## L02: atomic propagation and original-operation undo

Reviewed the live implementation against L02-02; immutable delivery and final
Cargo regression results were pending at this report's commit. Accepted source
foundations include an IMMEDIATE transaction, canonical request identity with
actor and caller order, the public outcome stored once, read-only donor behavior,
revision conflict collection and exact editable snapshot restoration.

Initial blockers and reviewed corrections:

- Undo initially checked only changed journal rows. It now checks every original
  public receipt target, including originally unchanged targets, before restoring
  changed rows. A later edit to a no-op target must conflict the entire undo.
- Segment project/file IDs originally lacked file-owner validation. Live scope
  checking now joins the project file and requires both project identities to
  match the declared project.
- Replay originally permissively decoded nested outcome fields and did not
  validate its applied operation ID. It now strictly decodes, validates public
  receipt identities/revisions and exact journal correspondence, and binds batch
  receipts back to the canonical target requests.

The executor added corruption cases for missing/extra/mismatched journal rows,
invalid snapshots, request hash/kind/schema/actor and wrong/unknown outcome
fields, plus no-op conflict cases. The seed now includes staged state, match
information, raw speaker/source and distinct notes/status/target. The executor
confirmed the restart test was corrected to close immediately after propagation,
perform the first original-ID undo on a reopened database, and reopen again to
verify persistence. Final source/hash and required tests remain the delivery
gate; no frontend/native durable-undo acceptance is inferred from this core review.

All remaining rival capabilities, scenarios, edition caveats and acceptance gates
stay in the full ATTACK_PLAN denominator. These initial deliveries do not replace
the broader ledger with a six-category subset.

## Final correction review

L12 correction `85e6db401f4212eb007097c9ce36de7131df9945` is accepted for initial
six-route restoration integration. Independently reran all four focused files:
26 tests passed, exit 0. The two original cross-worktree reproducers also passed
unchanged, exit 0. Source review confirms committed-only additive overlays retain
initially loaded characters alongside new creations, per-character request
sequence prevents unrelated creates from suppressing phases, and a durable phase
receipt remains visible when refresh fails. Async operations capture the actual
project session token; a same-ID new session resets overlays and local generation
when the view opens. This resolves the three earlier findings at `36b59e2`.
Overlays rely on this surface's additive-only contract and need revision before
adding update/delete behavior. Central registration, core policy-test execution
and native create/restart remain separate gates.

L02 immutable `b07935cbb9723f37919197e618fd44c88c941476` is accepted for initial
core batch/undo integration after reviewing the final committed source. Confirmed
the first undo runs after closing/reopening the database, and all three reviewed
production corrections remain present. Implementer reports `services::batch_edit`
14/14 passed and `cli_segment_edit` 5/5 passed. The `services::edit` filter selected
zero tests and is not counted as test coverage. L15 ran no Cargo. Frontend/native
operation wiring and full L02 acceptance remain open.

## L02-03: frontend atomic batch review

Adapter/API `ff66edbd79bb5242ffd35399f1f34e283f69115f` is source-approved for its
frozen seam: strict desktop input without caller actor, core delegation inside
`spawn_blocking`, matching request/response types, silent invoke context, safe
revision checks and explicit unsupported browser behavior. Root reports three
adapter Rust tests passing; L15 ran no Cargo.

Store `8904871ddb47a1e0ce4886812a7f53fe32f51753` is rejected pending correction.
Reviewed the committed L02-03 packet and actual code. Queue barriers are installed
synchronously across donor/targets, exact IDs survive ordinary transport retries,
and snapshots merge onto composite identity rows. However, independent adversarial
tests reproduce five contract failures:

1. Denied native edit/save authority still dispatches propagation. Neither new
   entry point checks the existing authority helpers.
2. An undo queued while attached dispatches after the project detaches before its
   grouped task begins; the task has no ownership preflight.
3. After a transport failure settles, an uncertain operation remains recorded but
   `settleEditorWrites()` returns true, permitting handoff without resolution.
4. Two synchronously queued propagation calls followed by a same-ID new session
   cancel the first but dispatch the second. Any existing pending record is
   treated as retry authority, even when the original never dispatched.
5. A native rejection arriving after a project switch overwrites the new project's
   error. Publication uses `stillAttached` captured before awaiting the native call.

The lane's dependency directory was unavailable at review time, so root authorized
an isolated detached checkout at the exact store commit:
`B:\housecat\.worktrees\accept-l02-03`. Fresh `npm ci --no-audit --no-fund`
installed 489 packages, exit 0. In that isolated checkout:

```text
npm test -- src/stores/editorStore.test.ts src/lib/batchEditApi.test.ts --maxWorkers=1
npx vitest run --config tests/acceptance/competitive/vitest.config.ts tests/acceptance/competitive/batch-review.test.ts
```

Observed results: existing 108 store and three API tests passed, exit 0; all five
independent review tests failed, exit 1. The committed independent test artifact
uses repository-local imports and requires the reviewed batch implementation;
this evidence-only branch's older production base does not provide that API.
No production files were changed. L02 is preparing a separate correction commit.

The reachable grid `batchPropagate` action still calls per-target `updateTarget`
and provides no original-operation undo. Retain this as a mandatory explicit
follow-up, alongside durable restart discovery and real native workflow evidence;
acceptance of the dialog path cannot certify full propagation parity.

Correction `746692d02f7a5a8859414a2f864ff2ee2b21d5f2` addresses the original five
findings: independently observed 115 store + three API tests and the original
five review tests pass. Applied the correction to the isolated review checkout;
its resulting source tree matches the immutable correction. Entry and dispatch
now enforce native authority; queued unsent duplicates cannot borrow retry
authority; undo checks its invocation after waiting; uncertainty blocks handoff;
late rejection publication rechecks the current owner.

Two additional tests fail, so store acceptance remains withheld:

- After a timeout, a same-ID session reload can show an empty donor. The only
  replay path validates fresh donor text before looking up the immutable pending
  request, so no retry invoke occurs and the uncertain operation keeps handoff
  blocked. Recovery must use the stored request under current retry authority;
  changed donor eligibility or an unloaded target window cannot erase that path.
- A successful old undo clears a different project's error. Its final cleanup
  checks the original propagation ID but publishes `error: null` without current
  project/session ownership. Global completion-record cleanup and current UI
  error publication need distinct guards.

Updated independent command result: seven tests selected, five passed, two
failed, exit 1. Root and L02 received both concrete reproducers.

Final root correction `da5a6679754bed91b4ab94746cc5c8fd90fd4c6b` is accepted for
the narrow dialog propagation/undo slice. Source review confirms retained inputs
are selected only for an uncertain operation matching the original project,
scope, donor and target set. The exact stored request is replayed under current
invocation authority/session checks; new requests still validate live rows.
Retained rows are not published as speculative editor state. Successful stale
undo completion cleans up its operation record without clearing a detached
project's error.

Independent verification in the isolated review checkout: 118 focused tests
passed, eight review tests passed (including root's all-rows-unloaded recovery
case), and `npm run typecheck` exited 0. The tested editor store blob was
`c29a876fed0cd52900a00c0e3cc8ceddc14de91f`, exactly matching the final commit.
No Cargo or native interaction was run by L15. Grid batch propagation migration,
restart-safe operation discovery and native workflow acceptance remain mandatory
separate gates.
