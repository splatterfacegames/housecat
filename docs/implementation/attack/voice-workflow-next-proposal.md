# Next narrative voice workflow: explicit attribution, boundaries, and phase context

Status: proposal only, prepared from integration `3332f63` on 2026-09-08.

## Decision

The next L12 user job is deliberately one connected desktop workflow:

1. A translator selects a segment in an open project and explicitly assigns a
   linked **narrative character** and one of that character's phases.
2. The translator may mark that selected segment as the explicit start of that
   phase in its file, gives the reason, sees the service-reported affected
   range, and may later clear or replace that boundary.
3. The translator opens that narrative phase, edits its prompt-relevant
   description and structured `VoiceSpec`, saves with conflict protection, and
   returns to the selected segment to see the persisted narrative context.
4. Restarting the isolated desktop application preserves the phase context,
   segment attribution, and boundary; a stale write is reported rather than
   overwriting a newer decision.

This supplies an actual path from a line in the editor to a narrative phase and
its editable context. It does **not** make a character card, a legacy
`VoiceProfile`, or a card-derived MT brief stand in for a narrative character
or phase.

## Current evidence

The prior reachability report is historical. At `3332f63`, the native command
module `src-tauri/src/commands/voice.rs` is exported and `main.rs` registers
these six commands:

| Registered command | Existing core target | Current reachable use |
|---|---|---|
| `list_characters` | `character::list_characters` | voice library fallback |
| `list_characters_for_project` | `character::list_characters_for_project` | voice library |
| `list_character_phases` | `character::list_phases` | voice library |
| `create_character` | `character::create_character` | voice library |
| `link_character_to_project` | `character::link_to_project` | voice library |
| `create_character_phase` | `character::create_phase` | voice library |

`CharactersView` mounts `VoiceLibraryView` under its **Narrative voices** tab.
That surface creates portable library characters, links them into the current
project, and creates phases. `STATUS.md` records an isolated native
create/link/phase/restart observation. It does not establish the workflow
proposed here.

`src/lib/voiceApi.ts` still has bindings for the following missing native
routes: character/phase update and deletion; aliases and resolution; raw
segment speaker/phase setters; boundary list/mark/clear/materialization; and
card import/export. Registering all of them would recreate a large, partly
unsafe surface without completing a translator job.

### The three identity domains stay separate

| Domain | Identity and owner | Existing UI/prompt path | Boundary for this slice |
|---|---|---|---|
| Narrative character/phase | Global `Character.id` plus portable `Character.key`; `CharacterPhase.id`, per-character phase key, and `project_characters` membership | `VoiceLibraryView`, `voiceApi`, `voiceStore`; `CharacterPhase.description` and `voice_spec` | This is the only domain selected or edited by this workflow. |
| Payload character card | Project-owned `CharacterCard.id`, `character_cards.data`, revisions, and speaker-to-card mapping | `CharactersView` card tabs and `character.rs::get_segment_voice_context`; `MTPanel` reads its `{ card_id, card_revision, brief }` response | No card ID, payload, revision, or speaker-card link is read or changed. A phase's verbatim `card_json` is not a `CharacterCard` relation. |
| Legacy/general voice profile | `Project.voice_profiles` / legacy profile data | No current narrative workflow caller | It is neither a phase nor a card and is out of scope. |

The core model `models::character::VoiceContext` is a narrative-shaped,
unwired data structure. The Tauri `commands::character::VoiceContext` has the
same convenient name but is a different card-only response. The latter remains
what `MTPanel` reads today. The next slice must name any new response
`NarrativeVoiceContext` and must not replace the card response or silently add
narrative context to provider requests.

## Why direct voice API commands are not the next route

`voiceApi.setSegmentSpeaker` and `voiceApi.setSegmentPhase` name
`set_segment_speaker` and `set_segment_phase`, but neither is registered.
Their apparent core targets are:

```rust
SegmentRepository::set_speaker(
    &self, id: &Uuid, speaker_id: Option<&Uuid>, source: Option<AttributionSource>
) -> DbResult<()>;
SegmentRepository::set_phase(
    &self, id: &Uuid, phase_id: Option<&Uuid>, source: Option<PhaseSource>
) -> DbResult<()>;
```

They are raw SQL updates. They do not compare `edit_revision`, increment it,
write `operations` / `operation_changes`, produce a receipt, or preserve an
undo chain. They must remain unregistered. The same is true of
`VoiceRepository::set_phase_for_range`, `clear_phases_for_character`, and
`SegmentRepository::bulk_set_phase`, which are materializer primitives.

There is already a safe single-line path. `services::edit::apply_edit` accepts
`EditSegmentRequest`, takes an immediate transaction, binds a canonical
operation ID and trusted actor, compares the segment's expected revision,
validates a whole `VoiceAssignment`, performs CAS, and journals before/after
`SegmentSnapshot` values. Its validation rejects a phase without a speaker,
provenance without its identity, an absent character, and a phase owned by a
different character. The desktop's `apply_segment_edit` command binds
`desktop:local` rather than accepting an IPC actor.

Its current validation does not prove that the character is linked to the
segment's project. Before the UI uses this route for narrative attribution,
L02 extends the validation query inside the same edit transaction to require a
`project_characters` row for that segment's project. It rejects a
global-but-unlinked character and never creates a project link as a side effect
of line attribution.

The existing `VoiceAssignment` is therefore the frozen line-attribution wire:

```text
voice: { set: {
  speaker_raw: <the imported raw tag, preserved verbatim>,
  speaker_id: <selected narrative Character.id>,
  speaker_source: "manual",
  phase_id: <selected CharacterPhase.id>,
  phase_source: "manual"
} }
```

Clearing sends a consistent whole assignment: `speaker_id`, `speaker_source`,
`phase_id`, and `phase_source` are all `null`; it preserves `speaker_raw` as
parser evidence. The UI never constructs a partial raw setter or uses the
payload-card speaker mapping.

## Required contract before implementation

The existing edit operation can journal one segment. A boundary changes a
boundary row and may re-materialize many segment voice assignments, while a
phase context has only `updated_at` and no revision or operation journal.
Those writes need a small shared contract before any new Tauri command is
registered.

### A. Versioned phase context

L00 freezes a schema/model extension owned by L12 and L02:

```text
CharacterPhase.revision: RevisionToken
UpdateNarrativePhaseContextRequest {
  operation_id, actor_id, project_id, phase_id, expected_revision,
  patch: { description: FieldChange<Option<String>>,
           voice_spec: FieldChange<Option<VoiceSpec>> }
}
NarrativePhaseContextReceipt { changed, phase }
```

Only `description` and `voice_spec` are editable in this slice. `key`,
`name`, `phase_index`, `card_format`, `card_json`, `example_segment_ids`, and
`legacy_file_id` remain untouched. In particular, an editor cannot
accidentally reserialize or erase an imported phase card while changing a
voice note.

The service must canonicalize the request without caller-controlled actor,
compare `CharacterPhase.revision` in its immediate transaction, verify that
the phase's character is linked to `project_id`, increment it on a real
change, record a replay-safe operation result, and persist an exact
before/after phase-context record. A retry with the same operation ID and
canonical request returns the original receipt; a reused ID with different
bytes is rejected; a stale revision returns a conflict. The schema owner must
choose a typed phase-change journal (or a typed extension of the operation
change record) rather than pretending a phase change is a `SegmentSnapshot`.

### B. Versioned, atomic boundary operation

Replace the exposed use of the current direct
`voice::mark_phase_boundary` / `clear_phase_boundary` flow with operation
requests. The raw service functions may remain internal compatibility helpers
until CLI/MCP callers migrate, but no new desktop route may call them directly.

```text
ApplyNarrativeBoundaryRequest {
  operation_id, actor_id,
  project_id, file_id, character_id, phase_id, from_segment_id,
  expected_anchor_revision,
  expected_boundary: Absent | Existing { boundary_id, revision },
  note
}
ClearNarrativeBoundaryRequest {
  operation_id, actor_id, project_id, file_id,
  boundary_id, expected_boundary_revision
}
NarrativeBoundaryReceipt {
  boundary_before: Option<VersionedPhaseBoundary>,
  boundary_after: Option<VersionedPhaseBoundary>,
  segment_changes: Vec<SegmentChangeReceipt>,
  result: BoundaryResult | ClearBoundaryResult
}
```

`decided_by` is not an IPC choice for the ordinary desktop action: its adapter
sets `Human`. Any later agent proposal has a separately reviewed, visible
route that supplies `Agent` and requires the existing explicit confirmation
semantics.

The implementation opens one immediate transaction, checks project/file/anchor
ownership and `expected_anchor_revision`, checks the visible boundary
precondition, verifies the selected phase belongs to the selected character
and that character is linked to the requested project, and recomputes all
phase decisions from rows read in that transaction. It CAS writes each changed
segment assignment, writes the boundary row and its
revision, writes the operation outcome, journals every changed segment plus
the typed boundary before/after record, and commits once. A failure or
conflict writes no boundary and no subset of re-materialized phases.

The current flow has separate connections for `upsert_boundary` or
`delete_boundary` and for each bulk phase update, no boundary revision, no
operation ID, and no journal for either the boundary or materialized rows.
Those are the gaps this contract closes. The existing materializer policy stays
unchanged: manual segment phases survive re-materialization; missing anchors
are reported as `needs_reanchor` and have no effect; no heuristic reads segment
text to invent a boundary.

### C. Narrative context read model

After the two write contracts exist, add a read-only core projection:

```rust
voice::narrative_context_for_segment(
    db: &Database,
    segment_id: &Uuid,
) -> Result<Option<NarrativeVoiceContext>, VoiceError>
```

`NarrativeVoiceContext` contains the segment's currently stored `VoiceScope`,
character and phase IDs/portable keys/display names, phase revision,
`description`, and `voice_spec`. It returns `None` for an unscoped segment and
never resolves a card mapping. Few-shot retrieval remains a separate provider
operation with its existing project settings and limit; this read does not
claim prompt injection or ICU/card semantics.

## Desktop implementation packet

### L12: narrative services, types, and focused core tests

Own the new phase-context and boundary services, strict request validation,
phase/boundary projection types, and narrative `voiceApi` declarations. Keep
raw repository primitives private to the services. Add tests for:

- phase context success, replay, reused operation ID, stale revision, and an
  attempted update that would touch `card_json`;
- mark, replace, and clear boundaries; anchor/project/file mismatch; stale
  anchor and boundary preconditions; atomic rollback after a forced segment
  failure; replay; exact segment/boundary journal records; manual phase
  preservation; and deleted-anchor `needs_reanchor` behavior;
- context read after restart, with no `CharacterCard` lookup.

L12 does not edit `schema.rs`, migrations, shared model registration, command
registration, or the central API barrel.

### L00: freeze and integrate shared seams

Own the migration number, fresh schema, common model/serde registration,
operation-journal extension, `services/mod.rs`, `commands/mod.rs`,
`main.rs`, and central bindings. Review whether the existing operation journal
can carry a typed boundary change without weakening its current
segment-snapshot decoder; if not, add an explicit typed table keyed by
operation ID. Register only these new commands after the contracts compile:

```text
get_narrative_voice_context
apply_narrative_phase_context
apply_narrative_phase_boundary
clear_narrative_phase_boundary
list_phase_boundaries
```

Adapters parse UUIDs, bind `desktop:local`, reject caller actor/decider fields,
and return typed outcomes unchanged. They do not register
`set_segment_speaker`, `set_segment_phase`, `bulk_set_phase`,
`rematerialize_phases`, or the broad unreviewed CRUD list.

### L02: editor-store mutation ownership

Add a `setNarrativeVoice` editor-store action that starts from the selected
segment's current full voice assignment and calls the existing
`segmentApi.applyEdit`. It owns operation UUID generation, expected revision,
receipt merge, queued-write state, and conflict presentation. It must preserve
the target state exactly: under the target-presence cutover, voice-only
operations keep both `target` and `target_present` unchanged, and must never
reintroduce string-only target projection.

L02 also extends `services::edit::validate_voice_assignment` so a manual
speaker is linked through `project_characters` to the segment's project before
the CAS/journal write. The helper currently receives only a connection and
`VoiceAssignment`; the change passes the request segment ID and checks the
link by joining that row's `project_id` to `project_characters`. Its focused
tests cover an unlinked global character, mismatched character/phase,
raw-speaker preservation, replay, and a journaled before/after line receipt.

L02 also owns the boundary/phase operation receipt merge and undo exposure once
the frozen journal says how those non-segment records are reversed. Until then,
the UI may display a successful boundary receipt but must not label an
unjournaled mutation undoable.

### L11: visible editor workflow

Add a narrative-voice inspector to the selected-segment workbench in
`EditorView` / `SourcePanel`, using L02's store actions and L12's read model.
It has:

- a character selector limited to the open project's linked narrative
  characters, then a phase selector limited to the selected character;
- clear labels for manual line attribution, phase source, raw speaker evidence,
  and current anchor health;
- **Set this phase from this line** with a required selected character and
  phase, and a conflict/error state that keeps the selection visible;
- **Start phase here** and **Clear boundary** controls with a visible note
  field, server-reported inclusive range/count, and a distinct
  `needs_reanchor` state; and
- an **Edit narrative phase context** entry point that edits only description
  and structured `VoiceSpec`, shows the phase revision, and reloads the
  narrative context after an applied receipt.

It consumes the existing `VoiceLibraryView` only to navigate to the selected
phase. It does not place raw card JSON in the form, manipulate payload-card
speaker links, or enable a card-specific MT toggle. L11 uses the shared
controls/tokens and validates narrow layouts; L12's current library forms are
not copied wholesale into the editor.

## Acceptance path

Use a new isolated desktop database and project with a file containing two
segments and a raw speaker tag. In the installed native UI:

1. Create/link a narrative character and two phases through the existing tab.
2. Select segment one, assign the character and phase one, and verify its
   revision and journal receipt advance while target text/presence do not
   change.
3. Mark phase two at segment two with a note. Verify the returned range,
   boundary row/revision, and segment phase receipts. Re-mark at the same
   anchor and clear it; verify replay and stale-precondition behavior.
4. Edit phase two's `description` and `voice_spec`; reopen the inspector and
   restart the application. Verify the narrative context uses the same
   character/phase keys and phase revision.
5. Attempt a foreign phase, stale segment revision, stale boundary revision,
   and a missing anchor. Each must fail without a partial boundary or segment
   restamp. Verify no card mapping/revision or legacy profile changed.

Run focused core, adapter, store, and component tests once the owners receive
the appropriate build leases, then repeat the installed native observation.
Browser mocks, direct repository calls, the card-only MT context, and the
previous create/phase/restart observation are not acceptance for this
workflow.

## Dependencies and non-goals

- The operation receipt, typed journal, undo policy, and target-presence-safe
  snapshot projection require L02 and L00. L12 must not invent a parallel
  journal.
- The narrative context is a local read model only. Provider selection,
  cancellation, bounded retry, prompt/model versioning, few-shot retrieval,
  screenshot context, and cloud destination consent remain later L12 work.
- Alias work queues, automatic speaker resolution, card import/export, phase
  reordering, card-payload editing, and card/profile migration are outside this
  packet. A raw parsed speaker tag remains evidence; no character or boundary
  is inferred from it.
- This proposal does not claim native visual acceptance, undo availability,
  MT quality, card revision behavior, or a complete L12 match gate.
