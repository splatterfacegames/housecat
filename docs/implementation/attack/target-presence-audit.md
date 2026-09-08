# Target Presence Audit

Status: source-backed audit and implementation proposal. The proposal in this
document is not a frozen contract.

Source reference: `790f67377bdc19cdaf946e5751c01fc4917a937a`
(`integration/attack-plan`).

## Purpose

HouseCat currently stores a segment target as a `String`. An empty string has
two possible meanings that the model cannot distinguish:

1. the segment has no translated target, so a monolingual writer should retain
   or emit the source value; or
2. a translator intentionally chose an empty translated value, so a JSON
   delivery should emit `""`.

This audit traces that distinction from parsing through persistence, editing,
history, undo, and export. It also identifies format metadata that can preserve
source-file syntax. Source-file syntax and translator intent are separate:

- **Syntactic target presence** means that the imported file contained a
  target element, plural form, or target cell, even if it was empty.
- **Intentional translated-empty** means that a user or automation explicitly
  chose an empty string as the translated delivery value.

The first does not prove the second. In particular, an empty PO `msgstr`
ordinarily represents an untranslated message. Its presence in a PO file is
valuable roundtrip evidence, but is not by itself evidence that a translator
approved an empty translation.

## Current JSON path

`crates/housecat-core/src/parser/json_i18n.rs:136-175` flattens an object into
`(key, text)` pairs. `parse_bytes` at `:191-228` projects every pair as:

```text
source = JSON value
target = ""
state = None
properties = {}
file metadata = default
```

JSON import therefore has no target syntax and records no target-presence
evidence. The JSON value is the source value.

`crates/housecat-core/src/parser/common.rs:49-76` defines `ParsedSegment` with a
`target: String` and no presence field. The shared import projection in
`crates/housecat-core/src/parser/mod.rs:121-145` copies that string into
`Segment.target` and sets `SegmentStatus::Translated` only when it is nonempty.
It also copies `ParsedSegment.properties` into `Segment.metadata.properties`.

The reverse projection in `crates/housecat-core/src/parser/mod.rs:149-162`
copies the same target string and properties back into `ParsedSegment`. It has
no information from which to reconstruct target presence.

The JSON writer at
`crates/housecat-core/src/parser/json_i18n.rs:231-254` selects its value with:

```rust
if segment.target.is_empty() {
    segment.source.clone()
} else {
    segment.target.clone()
}
```

Consequently an intentional empty target exports the source text. For a source
value `"Save"`, both an untouched segment and a segment intended to deliver
`""` export `"Save"`.

All main file adapters reach this shared projection:

- Desktop import and persistence use
  `src-tauri/src/commands/file.rs:122-133`; desktop export uses `:250-303` and
  the shared wrapper at `:358-367`.
- CLI import uses
  `crates/housecat-headless/src/cli/file.rs:76-82,112-166`; CLI export uses
  `:188-215,257-265`.
- MCP import uses
  `crates/housecat-headless/src/mcp/server.rs:1375-1442`; MCP export uses
  `:1458-1505`.

The desktop git checkpoint path is a separate seam.
`src-tauri/src/commands/git.rs:495-555` reduces segment targets to
`HashMap<String, &str>`. For JSON and other non-XLIFF formats, it reparses the
file, assigns only `ParsedSegment.target`, and invokes the format writer. An
empty JSON target therefore takes the same source fallback. Its XLIFF path at
`:558-640` also carries target text without target intent.

## Model and database state

`crates/housecat-core/src/models/segment.rs:8-68` defines `Segment.target` as a
`String`. It has no target-presence field. The methods at `:70-139` use string
emptiness for `is_translated`, status advancement, and confirmation.

The `segments` table in
`crates/housecat-core/src/db/schema.rs:178-205` stores:

```text
target TEXT NOT NULL DEFAULT ''
status TEXT NOT NULL DEFAULT 'draft'
metadata TEXT
edit_revision INTEGER NOT NULL DEFAULT 0
```

There is no presence column. `SegmentRepository::create_segment` and
`bulk_insert_segments` in
`crates/housecat-core/src/db/segment_repo.rs:23-57,261-310` persist target and
metadata separately. `row_to_segment` at `:511-570` loads them, but malformed
metadata silently becomes `SegmentMetadata::default()` at `:522-525`.
Migration or compatibility code that consults format metadata must use a
strict decoder rather than this permissive legacy mapping.

The repository's direct target writers at
`crates/housecat-core/src/db/segment_repo.rs:152-195` update target,
status, and optionally match information. They do not update metadata,
`edit_revision`, operation history, or any presence state.

## Edit APIs and status counterexamples

`FieldChange<T>` in
`crates/housecat-core/src/models/operation.rs:28-45` distinguishes `Keep` from
`Set(T)`. `SegmentPatch.target` at `:47-64` is a
`FieldChange<String>`. The TypeScript mirror is
`src/types/operation.ts:14,32-40`.

At the request boundary, `Set("")` therefore records that a caller supplied an
empty string. `canonical_edit_request_json` in
`crates/housecat-core/src/services/edit.rs:292-304` preserves that request in
the operation log. The intent does not survive as entity state:

- `apply_patch` at `:431-460` assigns only the string.
- `same_editable_state` at `:463-483` compares only target text and other
  existing snapshot fields.
- If the stored target and status are already identical, `apply_edit` at
  `:190-212` records a successful `changed: false` outcome and writes no
  `operation_changes` row.

Stored status cannot recover presence. The current writers create all relevant
counterexamples:

- The desktop checked editor save travels through
  `src/lib/api.ts:520-542` and
  `src-tauri/src/commands/edit.rs:14-62`. `saveSegment` in
  `src/stores/editorStore.ts:1081-1115` saves the target with `draft` status.
  A nonempty target may therefore be draft.
- Desktop `clearAllTargets` at
  `src/stores/editorStore.ts:2360-2477` explicitly means reset to empty and
  stores empty target plus draft status.
- The unchecked desktop command in
  `src-tauri/src/commands/segment.rs:43-63` accepts an arbitrary target and
  status. Desktop find/replace at `:274-340` retains the previous status even
  when replacement produces an empty string.
- Desktop status changes in `src/stores/editorStore.ts:1404-1448` rewrite the
  current target through the unchecked API. Batch MT in
  `src/lib/batchTranslationApi.ts:472-495` also uses the direct writer.
- CLI `UpdateTarget` in
  `crates/housecat-headless/src/cli/segment.rs:33-45,198-205` uses the durable
  patch but defaults status to draft. CLI find/replace at `:247-304` uses the
  direct writer and retains status.
- MCP declares target as a required string at
  `crates/housecat-headless/src/mcp/server.rs:332-345`. Its handler at
  `:970-1014` defaults status to translated even when the supplied target is
  empty. MCP find/replace at `:1016-1060` uses the direct writer and retains
  status.
- Pretranslation tests emptiness at
  `crates/housecat-core/src/services/pretranslate.rs:205-208` and writes via
  `update_segment_with_match` at `:281-286`. The desktop project pretranslation
  path uses the same direct repository method.

An empty target can therefore be draft, translated, reviewed, or approved, and
a nonempty target can be draft. Status is workflow state, not target presence.
The current direct writers also do not reliably advance `edit_revision`, so
revision is not a presence signal.

## Durable history and undo

`SegmentSnapshot` at
`crates/housecat-core/src/models/operation.rs:115-128` contains `target: String`
but no target presence. The TypeScript mirror at
`src/types/operation.ts:50-61` has the same shape.

`OperationRepository::insert_segment_change` in
`crates/housecat-core/src/db/operation_repo.rs:489-510` serializes before and
after snapshots into `operation_changes`. Snapshot loading at `:514-617`
selects no metadata or presence field. The CAS update at `:620-652` writes no
presence field.

Legacy revision history also stores only text. The schema at
`crates/housecat-core/src/db/schema.rs:533-549` defines
`segment_revisions.target_text`, and `SegmentRevision` in
`crates/housecat-core/src/db/revision_repo.rs:47-70` exposes only that string.

Exact batch undo in
`crates/housecat-core/src/services/batch_edit.rs:717-777` compares the live
snapshot with the recorded after snapshot using `same_editable_state`, then
restores the recorded before snapshot. With presence omitted, it cannot detect
a presence-only conflict or restore a presence-only change. Propagation and
grid validation also use target emptiness for donor and recipient eligibility
at `:313,567-585,2358,2377`.

The frontend's local history has the same limitation.
`HistoryEntry` in `src/stores/editorStore.ts:280-288` stores only
`previousValue` and `newValue`. `pushHistory`, undo, and redo at `:2481-2546`
compare only those strings and suppress equal values. An absent-empty to
intentional-empty action cannot become dirty or enter local undo history
without an explicit target-state input.

## Existing format evidence

Format evidence answers what the imported file contained. It does not, without
additional edit history, answer what a user later intended.

| Format | Retained evidence | What it proves | Limitation |
| --- | --- | --- | --- |
| JSON | None. Per-segment properties and file metadata are empty. | The imported JSON value became source text; no translated target was imported. | An empty stored target after later edits has no JSON-specific intent proof. |
| PO plural | `metadata.properties["msgstr_N"]` exists for each parsed plural form, including an empty form. See `crates/housecat-core/src/parser/po.rs:269-317`. | A plural form with that index existed syntactically in the imported PO. | Empty `msgstr` normally means untranslated. The property is format write-back context and can be stale after target edits. |
| PO singular and file structure | PO retains the source template in file metadata at `crates/housecat-core/src/parser/po.rs:509-527`. | Template binding can recover original `msgstr` syntax. | Template syntax is not translated-empty user intent, and it does not record later direct edits. |
| SDLXLIFF | The segment binding retains original target text and digest at `crates/housecat-core/src/parser/sdlxliff_preserved.rs:35-50,163-201`. The retained template recovers target range and self-closing shape at `:145-153,245-300,704-822`. | The original SDLXLIFF target structure can be validated and reproduced. | The scanner requires a target binding. Its existence still does not mean an empty target was intentionally translated, and the binding describes import state rather than later direct edits. |
| CSV/TSV | File metadata `csv_columns` records an optional target column at `crates/housecat-core/src/parser/csv.rs:45-59,535-548`. Sequential `csv_field_N` properties and the quoted mask preserve row cells at `:578-635`. | Whether the imported file had a target column and whether a row contained the target cell can be reconstructed. | An empty cell is syntax, not approval of an empty translation. The properties describe the imported row. |
| Generic XLIFF | No dedicated target-presence evidence. Parsing initializes target to empty and fills it when target text is read; the writer always creates a target element. See `crates/housecat-core/src/parser/xliff.rs:86-105,409-419`. | Target text is retained when nonempty. | Missing and empty targets collapse. |

PO's writer demonstrates the correct separation between content authority and
format metadata. At `crates/housecat-core/src/parser/po.rs:662-689`, plural key
presence controls which forms exist, while `segment.target` remains the
canonical text for form zero. Tests at `:1171-1241` verify explicit empty and
sparse plural forms. The comments at `:911-925` explicitly reject using stale
metadata as a replacement for edited target text.

Other monolingual or source-template writers, including YAML, Java properties,
Lua, RESX, Android XML, SRT, VTT, Markdown, and script formats, generally use
empty target as a request to write or retain source. Their layout templates do
not provide a generic record of later target-edit intent.

## Incompatibilities a contract must resolve

1. **A string-only target cannot represent both states.** Request history can
   show that a caller supplied an empty string, but export reads the segment,
   not the last request.
2. **`Set("")` already means clear in existing clients.** Reinterpreting all
   historical or current empty sets as intentional translated-empty would
   change desktop clear-all and other established behavior.
3. **Status and revision are not presence.** Verified writer paths produce
   contradictory combinations and direct writers bypass revision history.
4. **Format metadata is not current edit intent.** PO, SDLXLIFF, and CSV retain
   valuable import syntax, but current target edits do not update those
   properties as generic presence state.
5. **Empty-target predicates are widespread.** Translation statistics,
   filters, pretranslation eligibility, propagation, QA, confirmation, TM
   writes, and several writers use text emptiness. The contract must state
   which of these use target presence, nonempty content, or workflow status.
6. **There are bypass export and edit paths.** The git checkpoint writer and
   direct repository updates cannot be left with string-only semantics if the
   main export path becomes presence-aware.

## Proposed target-state contract

The following is a proposal for review, not an implementation decision.

Keep one authoritative target text and add only orthogonal presence state. A
possible target edit API is a dedicated intent:

```text
Keep
Set(String)   // the target is present; String may be empty
Unset         // no translated target is present
```

Under that proposal, the existing `{ "set": "text" }` wire shape remains
usable, `{ "set": "" }` means intentional translated-empty for the new
request schema, and `unset` performs the current reset/untranslated action.
Presence is not inferred from status.

Persistence would keep `Segment.target` as the only text value and add a typed
boolean or equivalent two-state representation. The invariant is:

- absent requires empty target text;
- present permits empty or nonempty target text.

No target text should be copied into metadata as a competing authority.
Format-specific metadata remains responsible for file structure.

A complete presence-aware state would have to travel atomically through:

- `ParsedSegment` and the shared model projections;
- `Segment` and the segments repository;
- canonical edit application and every direct target writer;
- `SegmentSnapshot`, state equality, CAS updates, receipts, and
  `operation_changes`;
- legacy revision display or restoration if that history is expected to be
  semantically exact;
- durable drafts and frontend undo/redo;
- JSON and git-checkpoint export.

For JSON, parse would create an absent target. Export would choose
`segment.target` whenever present, including `""`, and choose `segment.source`
when absent.

Adapter behavior would also need one explicit reset operation:

- Desktop clear-all sends `Unset`. An explicit translated-empty action is
  required because typing into an already empty editor currently creates no
  text change or history entry.
- CLI and MCP distinguish setting an empty string from unsetting the target.
- Find/replace defines whether absent targets are skipped. A replacement
  applied to a present target remains present even if the result is empty.
- MT, pretranslation, and propagation define whether an empty generated value
  is rejected or stored as present; they do not infer the answer from status.

## Legacy request and receipt compatibility

Existing stored operations must retain their original meaning and canonical
bytes.

The edit request schema is currently `1` at
`crates/housecat-core/src/services/edit.rs:19`. Under schema 1,
`FieldChange::Set("")` was a clear into the single empty-string state. A new
schema may assign distinct `Set("")` and `Unset` meanings, but it must not
reinterpret a stored schema-1 request.

`apply_edit` currently canonicalizes against one global request schema before
looking up an existing operation at
`crates/housecat-core/src/services/edit.rs:68-96`. A compatible implementation
would need stored-schema-aware retry comparison. A retry of an existing
schema-1 operation must be compared with the schema-1 canonical serializer and
return the stored outcome without changing `request_json`, its hash, or its
meaning. New operations can use a new schema after that contract is frozen.

Receipt compatibility needs separate care. `decode_canonical` in
`crates/housecat-core/src/services/batch_edit.rs:2473-2484` parses stored JSON,
serializes it again, and rejects it if the JSON value changes. Simply adding a
defaulted presence field to `SegmentSnapshot` would deserialize an old receipt
and then serialize an extra field, making valid historical JSON appear
noncanonical.

A compatible implementation needs a version-aware stored snapshot and receipt
decoder. It should validate the original legacy shape with the legacy shape,
preserve the stored bytes, and only then resolve it into current in-memory
state. New receipts can require the new field. This applies to both
`operations.outcome_json` and `operation_changes.before_json/after_json`.

Batch, grid, and undo request schemas are also currently `1` at
`crates/housecat-core/src/services/batch_edit.rs:27-32`. If presence changes
donor or recipient eligibility, pending and historical schema-1 operations
must continue to be interpreted under their original rules, or a separately
specified compatibility transition must handle them.

## Open migration and compatibility decisions

No database schema number or migration is reserved by this audit. The
following choices remain open for the implementation contract:

1. **Storage representation.** Decide between a dedicated typed column and a
   different validated representation. Opaque format metadata alone is
   insufficient because it is permissively decoded and not covered by current
   editable snapshots.
2. **Legacy current rows.** A nonempty legacy target proves that target text is
   present. An empty row needs format and history context. Legacy JSON imports
   have no target proof. PO, SDLXLIFF, and CSV can retain import-time syntactic
   evidence, but that evidence may be stale after an unjournaled edit.
3. **Meaning of imported empty bilingual syntax.** Decide whether an empty PO
   form, SDLXLIFF target, or CSV target cell initializes the new semantic state
   as absent, present-empty, or a format-specific state. Syntactic presence
   alone must not be described as user intent.
4. **Historical snapshot resolution.** Decide how schema-1 snapshots without
   presence are presented and restored. Options include preserving their
   legacy single-empty-state behavior, reconstructing state where strict
   format evidence and operation history are sufficient, or surfacing a
   targeted ambiguity result. The compatibility decision should preserve
   previously valid exact undo where its legacy meaning remains well-defined;
   this audit does not require broadly denying historical undo.
5. **Ambiguous direct writes.** Direct target writers did not record intent or
   reliably advance revision. Decide a policy for empty rows that may have
   passed through those writers. Status and revision are excluded as inference
   inputs.
6. **Translatedness.** Decide whether intentional translated-empty counts as
   translated for statistics, filters, pretranslation, QA, confirmation, TM,
   and propagation. These consumers need named predicates rather than
   continuing to share `target.is_empty()` accidentally.

## Minimum cross-owner seams

The smallest complete implementation spans these ownership boundaries:

- Parser/model: `crates/housecat-core/src/parser/common.rs`,
  `crates/housecat-core/src/parser/mod.rs`,
  `crates/housecat-core/src/parser/json_i18n.rs`, and
  `crates/housecat-core/src/models/segment.rs`.
- Edit model/service: `crates/housecat-core/src/models/operation.rs`,
  `crates/housecat-core/src/services/edit.rs`, and
  `crates/housecat-core/src/services/batch_edit.rs`.
- Persistence/history: `crates/housecat-core/src/db/schema.rs`, the selected
  migration implementation, `crates/housecat-core/src/db/segment_repo.rs`,
  `crates/housecat-core/src/db/operation_repo.rs`, and
  `crates/housecat-core/src/db/revision_repo.rs`.
- Other core target writers and predicates:
  `crates/housecat-core/src/services/pretranslate.rs`, QA/TM consumers, and
  project statistics queries.
- Desktop: `src-tauri/src/commands/file.rs`,
  `src-tauri/src/commands/git.rs`, `src-tauri/src/commands/segment.rs`,
  `src-tauri/src/commands/edit.rs`, `src/lib/api.ts`,
  `src/types/segment.ts`, `src/types/operation.ts`,
  `src/lib/segmentStatus.ts`, `src/stores/editorStore.ts`, and batch MT.
- Headless: `crates/housecat-headless/src/cli/file.rs`,
  `crates/housecat-headless/src/cli/segment.rs`, and
  `crates/housecat-headless/src/mcp/server.rs`.

Implementing only the JSON writer would fix neither persistence nor undo.
Implementing only a presence field would leave clear-all, direct target
writers, stored canonical JSON, and git checkpoint delivery inconsistent.
