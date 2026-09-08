# L12 voice route reachability and smallest desktop restoration design

Prepared at dispatch base `cd5d446f7910ca33ff8023adf33f480d555c726e`.
The packet blob at that base is
`c23d01fc62314e9403065a37201ac37da47a495a`. This is source-derived
inventory, not a native-app observation.

## Finding

`src/lib/voiceApi.ts` and `src/stores/voiceStore.ts` describe a complete
character/phase/boundary client, but no one registers any of its invoke names
in the desktop application. `src-tauri/src/commands/mod.rs` has no voice
command module, and `src-tauri/src/main.rs` registers only the unrelated
project-owned character-card commands. The phase model is consequently
reachable through `housecat-headless voice` and MCP, but not through the
desktop. There is also no component that consumes `useVoiceStore`; the only
call to it is project-context setup in `src/hooks/useEditorWorkspaceData.ts`.

The current reachable **Characters** screen is
`src/components/views/CharactersView.tsx`, mounted by `src/App.tsx` for the
`characters` sidebar route. It uses `useCharacterStore` and `characterApi` in
`src/lib/api.ts`, not `voiceApi`.

## The data domains must remain separate

| Domain | Durable identity and scope | Current desktop surface | Purpose | Do not do |
| --- | --- | --- | --- | --- |
| Payload character card | `CharacterCard.id`; owned by `character_cards.project_id`; optional cross-project link in `project_character_cards` | `CharactersView` + `characterStore` + `characterApi` | Preserve editable SillyTavern V2/V3-style `CharacterCardData`, arbitrary `extra` keys, avatar, revisions, speaker-card links, review and explicit rework queue | Do not treat `CharacterCard.id` as a `Character.id`, overwrite its payload with a distilled voice spec, or redirect its current speaker mapping to a phase record. |
| Narrative character and phase | Global `Character.id`, portable unique `Character.key`; phase `CharacterPhase.id`, unique-per-character `key`; project membership is `project_characters` | No reachable desktop component; intended client is `voiceApi`/`voiceStore` | Attribute parsed speakers, keep explicit narrative phases/boundaries, and write portable `voice_character_key` / `voice_phase_key` to translation units | Do not derive identity from display names, use a card revision as a phase, or infer boundaries from text. |
| Legacy/general `VoiceProfile` | `voice_profiles.id`, a project model field (`Project.voice_profiles`) | No current desktop caller found in this trace | General tone-assessment profile, distinct from both a narrative phase and the current payload-card `voice_brief()` | Do not silently collapse it into either character model. |

`CharacterPhase.card_json: Option<String>` is a deliberate **verbatim imported
card payload**, while `voice_spec: Option<VoiceSpec>` is its distilled prompt
projection. This is an internal phase import/export representation, not a
foreign key or a link to `character_cards`. `character_cards.data` has its own
payload and unknown-key preservation. The present schema has no relation
between the two character domains. The first restoration must preserve that
fact: it may display a phase's own imported-card metadata, but it must not
invent a relationship or migration. A later explicit contract can introduce a
nullable association/mapping if a product job requires one.

## Invoke-to-desktop route inventory

Every command name in the first column is invoked in `src/lib/voiceApi.ts`.
The “registration” column records the actual result of searching
`src-tauri/src/commands` and `src-tauri/src/main.rs` at the dispatch base.
All rows are **missing**, not merely untested. The `voiceStore` caller column
is a source caller, not evidence of a rendered screen.

| Invoke name | Core service / repository with actual signature | `voiceStore` caller | Tauri registration | Reachable screen |
| --- | --- | --- | --- | --- |
| `list_characters` | `character::list_characters(&Database) -> Result<Vec<Character>>` | `loadCharacters` fallback | Missing | None |
| `list_characters_for_project` | `character::list_characters_for_project(&Database, &Uuid) -> Result<Vec<Character>>` | `loadCharacters` | Missing | None |
| `get_character` | `character::get_character(&Database, &Uuid) -> Result<Option<Character>>` | None | Missing | None |
| `create_character` | `character::create_character(&Database, &str, &str) -> Result<Character>` | `createCharacter` | Missing | None |
| `update_character` | `character::update_character(&Database, &Character) -> Result<()>` | None | Missing | None |
| `delete_character` | `character::delete_character(&Database, &Uuid) -> Result<()>` | None | Missing | None |
| `set_character_default_phase` | `character::set_default_phase(&Database, &Uuid, Option<&Uuid>) -> Result<Character>` | None | Missing | None |
| `link_character_to_project` | `character::link_to_project(&Database, &Uuid, &Uuid, Option<&Uuid>) -> Result<()>` | `createCharacter` | Missing | None |
| `unlink_character_from_project` | `character::unlink_from_project(&Database, &Uuid, &Uuid) -> Result<()>` | None | Missing | None |
| `list_project_characters` | `character::list_project_characters(&Database, &Uuid) -> Result<Vec<ProjectCharacter>>` | None | Missing | None |
| `list_character_phases` | `character::list_phases(&Database, &Uuid) -> Result<Vec<CharacterPhase>>` | `loadCharacters`, `loadPhases` | Missing | None |
| `create_character_phase` | `character::create_phase(&Database, &Uuid, &str, &str, Option<i32>) -> Result<CharacterPhase>` | `createPhase` | Missing | None |
| `update_character_phase` | `character::update_phase(&Database, &CharacterPhase) -> Result<()>` | None | Missing | None |
| `delete_character_phase` | `character::delete_phase(&Database, &Uuid) -> Result<()>` | None | Missing | None |
| `list_character_aliases` | `character::list_aliases(&Database, &Uuid) -> Result<Vec<CharacterAlias>>` | None | Missing | None |
| `list_character_aliases_for_project` | `character::list_aliases_for_project(&Database, &Uuid) -> Result<Vec<CharacterAlias>>` | None | Missing | None |
| `add_character_alias` | `character::add_alias(&Database, &Uuid, Option<Uuid>, &str) -> Result<CharacterAlias>` | `mapSpeakerToCharacter` | Missing | None |
| `remove_character_alias` | `character::remove_alias(&Database, &Uuid) -> Result<()>` | None | Missing | None |
| `list_unattributed_speakers` | `VoiceRepository::list_unattributed_speakers(&Uuid)` or `::list_unattributed_speakers_in_file(&Uuid)` | `loadUnattributed` | Missing | None |
| `resolve_speakers` | `voice::resolve_speakers(&Database, &Uuid) -> Result<ResolveSpeakersResult, VoiceError>` | `mapSpeakerToCharacter` | Missing | None |
| `set_segment_speaker` | `SegmentRepository::set_speaker(&Uuid, Option<&Uuid>, Option<AttributionSource>) -> DbResult<()>` | `setSegmentSpeaker` | Missing | None |
| `set_segment_phase` | `SegmentRepository::set_phase(&Uuid, Option<&Uuid>, Option<PhaseSource>) -> DbResult<()>` | None | Missing | None |
| `mark_phase_boundary` | `voice::mark_phase_boundary(&Database, &MarkPhaseBoundary) -> Result<BoundaryResult, VoiceError>` | `markBoundary`, `confirmBoundary` | Missing | None |
| `clear_phase_boundary` | `voice::clear_phase_boundary(&Database, &Uuid) -> Result<ClearBoundaryResult, VoiceError>` | `clearBoundary` | Missing | None |
| `list_phase_boundaries` | `voice::list_phase_boundaries(&Database, &Uuid)` or `::list_phase_boundaries_for_file(&Database, &Uuid)` | `loadBoundaries` | Missing | None |
| `rematerialize_phases` | `voice::rematerialize_phases(&Database, &Uuid) -> Result<MaterializeResult, VoiceError>` or `::rematerialize_file(&Database, &Uuid, &Uuid)` | None | Missing | None |
| `import_sillytavern_card` | `character::import_sillytavern_card(&Database, &str, &CardImport) -> Result<ImportedCard>` | None | Missing | None |
| `import_sillytavern_card_file` | `character::import_sillytavern_file(&Database, &Path, &CardImport) -> Result<ImportedCard>` | None | Missing | None |
| `export_characters_to_files` | `character::export_characters_to_files(&Database, &Uuid, &Path) -> Result<ExportReport>` | None | Missing | None |

The existing desktop registration is instead the card family:
`list_character_cards`, `get_character_card`, `create_character_card`,
`save_character_card`, `unlink_character_card`,
`delete_character_card_globally`, `list_character_card_revisions`,
`import_character_card`, `export_character_card`, `read_character_avatar`,
`list_project_speakers`, `set_speaker_card`, `get_segment_character_card`,
`get_segment_voice_context`, `check_voice_consistency`,
`list_stale_character_segments`, `request_character_rework`,
`list_rework_requests`, and `update_rework_request`. These are implemented in
`src-tauri/src/commands/character.rs` and registered in `src-tauri/src/main.rs`.
They do not implement any row above.

## Smallest coherent desktop user job

The first desktop job should be: **within an open project, list its linked
narrative characters; create one using an explicit portable character key;
create an explicit first phase; close and reopen the voice library and see the
same character and phase.** It deliberately omits card import, aliases,
boundary stamping, rework, and edits. The existing `CharactersView` remains
the payload-card workspace.

### Proposed desktop surface

Add a small `VoiceLibraryView` as a separate route/tab from `CharactersView`.
It consumes only `useVoiceStore`, shows the current project's linked
`Character[]`, and shows `phasesByCharacter[selectedCharacter.id]` after
selection. Its empty state provides two simple actions:

1. **New narrative character**: collect `key` and `name`; submit
   `voiceStore.createCharacter(key, name)`. That existing action creates the
   global character then calls `link_character_to_project(projectId,
   character.id, null)`. It must display an invoke failure instead of adding a
   speculative local record.
2. **New phase**: when a selected character exists, collect `key` and `name`;
   submit `voiceStore.createPhase(characterId, key, name)`. The existing action
   calls `create_character_phase(characterId, key, name, null)` and reloads
   phases. `null` preserves the core service's “append after current phases”
   behavior.

On entry/project selection, call `setProjectId(projectId)` and `reload()`;
reloading must read from the desktop commands again, which is the reopen
oracle. The UI should label these records “Narrative character” and “Phase” to
avoid implying that they are the project card gallery. It needs no new global
store, shared control, schema, migration, card copy, or relation.

### Coordinator-owned native adapter seam

L00 owns central API/registration. The smallest required adapter is a new
`src-tauri/src/commands/voice.rs`, exported from `commands/mod.rs` and
registered from `main.rs`. Its initial registration set should be only the six
commands required by this job:

```rust
list_characters_for_project(state, project_id) -> Result<Vec<Character>, String>
list_characters(state) -> Result<Vec<Character>, String>
list_character_phases(state, character_id) -> Result<Vec<CharacterPhase>, String>
create_character(state, key, name) -> Result<Character, String>
link_character_to_project(state, project_id, character_id, default_phase_id) -> Result<(), String>
create_character_phase(state, character_id, key, name, phase_index) -> Result<CharacterPhase, String>
```

Each command should parse string UUID arguments with the existing command
module helper style, forward to the signatures in the table, and return Rust
models unchanged so the snake_case `src/types/voice.ts` contract remains true.
`default_phase_id: Option<String>` becomes `Option<Uuid>` and `phase_index:
Option<i32>` remains optional. `create_character` needs the same nonblank
validation policy L00 chooses for the native command; the core currently
enforces uniqueness through the repository but does not trim/validate UI input.

The initially unused `list_characters` is justified by the current
`voiceStore.loadCharacters` fallback. Alternatively, L00 may remove that
fallback in a reviewed follow-up; this packet does not authorize changing the
store.

### Serialization and native acceptance contract for the follow-up slice

Desktop invocation tests must assert the exact Tauri names and camelCase
argument keys from `voiceApi.ts`, while asserting snake_case result fields:

```text
create_character { key: "tokimeki-4/miyako", name: "Miyako" }
  -> Character { id: UUID, key: "tokimeki-4/miyako", default_phase_id: null, ... }
link_character_to_project { projectId, characterId, defaultPhaseId: null } -> null
create_character_phase { characterId, key: "p1-shy", name: "Act 1", phaseIndex: null }
  -> CharacterPhase { character_id: characterId, key: "p1-shy", phase_index: 0, ... }
```

The native observation must use a newly created isolated Windows DB/profile:
create a project, create/link the narrative character and phase in the desktop,
restart that same isolated app/profile, reopen `VoiceLibraryView`, and verify
the character key plus phase key/index from the native UI and DB/API response.
Browser mocks, the current card screen, and the existing headless test
`crates/housecat-headless/tests/cli_voice.rs` are not proof of this route.

## Source evidence and scope boundaries

- `crates/housecat-core/src/services/character.rs` and
  `services/voice.rs` already provide the business behavior. The headless
  `voice` CLI calls these services directly and
  `crates/housecat-headless/tests/cli_voice.rs` exercises the full
  speaker/phase/boundary flow against a temporary database.
- `voice::mark_phase_boundary` is the sole writer for phase-boundary rows and
  requires `MarkPhaseBoundary { project_id, character_id, phase_id, file_id,
  from_segment_id, note, decided_by }`. Boundary UI and stale-line/rework work
  remain later slices; this restoration must not surface a heuristic or add an
  alternate boundary writer.
- `src/lib/characterCardApi.ts` and `src/stores/characterCardStore.ts` are a
  stale file-based API/type family whose invokes and camelCase model do not
  match current Tauri card commands. They have no consumer found by this trace
  and are not a basis for restoring the screen.

## Verification status

`rg` source inventory was performed at the dispatch base. No frontend tests,
Rust tests, desktop build, or native application run was performed because this
slice is documentation-only. Native reachability remains unverified until the
coordinator wires commands and a follow-up performs the isolated native
create/restart observation. No product capability claim follows from this
report.
