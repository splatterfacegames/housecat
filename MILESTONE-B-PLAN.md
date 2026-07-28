# Milestone B — Voice model, speaker attribution, voice-scoped TM

Implementation plan for section 6 of [DESIGN-voice-aware-mt.md](DESIGN-voice-aware-mt.md).
Milestone A (headless core) is complete; orchestration now lives in
`housecat_core::services`, and new orchestration belongs there too.

## Findings that shape the design

1. **There are already two character systems, and the DB one is dead.**
   `character_cards` / `character_card_groups` / `project_character_cards` exist
   (migration 3) with a full `CharacterCardRepository`, but every caller —
   `commands/character_card.rs`, `cli/character.rs` — uses the *file*-based
   `housecat_core::character::CharacterCardManager` instead. The repository has
   no callers outside its own tests. The two are incompatible: file cards use
   8-hex-char short ids, the table expects UUIDs.
2. **`PRAGMA foreign_keys = ON`** (`db/connection.rs`), so new FKs are enforced
   at runtime and every `ADD COLUMN ... REFERENCES` must default to NULL.
3. **`segment_repo::row_to_segment` uses named column access** (commented "for
   robustness") and queries use `SELECT *`, so adding columns only requires
   touching the INSERT sites.
4. **The migration idiom is dual:** full DDL in `SCHEMA_SQL` *and* an idempotent
   migration arm, every ALTER guarded by a `pragma_table_info` check.

Also noted: `parser/csv.rs` and `parser/html.rs` are not declared in
`parser/mod.rs` and reference a `Parser` trait that does not exist — dead,
uncompiled code. And file import discards `ParsedSegment.properties` entirely.

## Locked decisions

1. **The database becomes authoritative; `.housecat/characters/` becomes an
   import/export format.** Voice-scoped matching must join segment → phase →
   character in SQL on the editor's hot path, `segments.speaker_id` needs
   referential integrity, and the Master TM is cross-project so voice scope must
   outlive any one project's files. The files keep working as a SillyTavern
   import surface and an explicit, committable export target.
2. **Leave `character_cards` alone.** `segment_revisions.character_card_id` has
   an FK to it, and changing an FK in SQLite means a table rebuild — the
   riskiest operation available on real user data — to save one dead CREATE
   TABLE. New tables get new names.
3. **Characters are library-global, linked to projects** via `project_characters`.
   The design doc says per-project, but the payoff (a character's voice memory
   in the Master TM being reusable in the sequel) needs globally stable identity.
   Mirrors the existing `character_cards` + `project_character_cards` pattern.
4. **TU voice scope is stored as portable text keys, not foreign keys.** TUs
   outlive any project's character rows. An FK with `ON DELETE SET NULL` would
   mean deleting a character silently converts scoped TUs into unscoped ones —
   which then become 100%-eligible everywhere, exactly the failure this
   milestone exists to prevent. Segments, which live and die with the database,
   get real FKs.
5. **Phase boundaries are never inferred.** Enforced structurally: one function
   writes the boundary table, it requires an explicit `phase_id` and anchor
   segment, and nothing anywhere derives a boundary from segment text.

## Migration — schema version 5

Additive only: no table rebuilds, no data rewrites, no DROP. Every `ALTER` is
`ADD COLUMN`, which is O(1) metadata-only in SQLite.

### New tables

```sql
CREATE TABLE IF NOT EXISTS characters (
    id TEXT PRIMARY KEY,
    key TEXT NOT NULL UNIQUE,          -- portable slug, e.g. "tokimeki-4/miyako"
    name TEXT NOT NULL,
    series TEXT,
    description TEXT,
    is_placeholder INTEGER NOT NULL DEFAULT 0,   -- "???", "Voice", "Crowd"
    default_phase_id TEXT,             -- no FK: avoids a circular FK with character_phases
    notes TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX IF NOT EXISTS idx_char_name ON characters(name);
CREATE INDEX IF NOT EXISTS idx_char_series ON characters(series);

CREATE TABLE IF NOT EXISTS character_phases (
    id TEXT PRIMARY KEY,
    character_id TEXT NOT NULL,
    key TEXT NOT NULL,                 -- unique per character, e.g. "p3-yandere"
    phase_index INTEGER NOT NULL,      -- narrative order, 0-based
    name TEXT NOT NULL,
    description TEXT,
    card_format TEXT,                  -- 'sillytavern_v2' | 'sillytavern_v3' | 'housecat'
    card_json TEXT,                    -- raw imported card, verbatim, never rewritten
    voice_spec TEXT,                   -- JSON distilled spec used for prompting
    example_segment_ids TEXT NOT NULL DEFAULT '[]',
    legacy_file_id TEXT,               -- short id from .housecat/characters, for remapping
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now')),
    UNIQUE (character_id, key),
    FOREIGN KEY (character_id) REFERENCES characters(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_cp_character ON character_phases(character_id, phase_index);
CREATE INDEX IF NOT EXISTS idx_cp_legacy ON character_phases(legacy_file_id);

CREATE TABLE IF NOT EXISTS character_aliases (
    id TEXT PRIMARY KEY,
    character_id TEXT NOT NULL,
    project_id TEXT,                   -- NULL = applies in every project
    alias TEXT NOT NULL,               -- raw as authored
    alias_normalized TEXT NOT NULL,    -- NFC + lowercase + whitespace-collapsed
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    FOREIGN KEY (character_id) REFERENCES characters(id) ON DELETE CASCADE,
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE
);
-- One tag resolves to at most one character. Structural, not checked in code.
CREATE UNIQUE INDEX IF NOT EXISTS idx_ca_unique
    ON character_aliases(IFNULL(project_id, ''), alias_normalized);
CREATE INDEX IF NOT EXISTS idx_ca_character ON character_aliases(character_id);

CREATE TABLE IF NOT EXISTS project_characters (
    project_id TEXT NOT NULL,
    character_id TEXT NOT NULL,
    default_phase_id TEXT,
    PRIMARY KEY (project_id, character_id),
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    FOREIGN KEY (character_id) REFERENCES characters(id) ON DELETE CASCADE,
    FOREIGN KEY (default_phase_id) REFERENCES character_phases(id) ON DELETE SET NULL
);

-- The ONLY authoritative record of where a narrative phase begins.
-- Written exclusively by services::voice::mark_phase_boundary.
-- Never inferred, never derived from text. A boundary applies from from_idx
-- onward until the next boundary for the same character in the same file.
CREATE TABLE IF NOT EXISTS character_phase_boundaries (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    file_id TEXT NOT NULL,
    character_id TEXT NOT NULL,
    phase_id TEXT NOT NULL,
    from_idx INTEGER NOT NULL,         -- segment ordinal within file
    from_segment_id TEXT,              -- anchor at authoring time; may dangle after reimport
    note TEXT,                         -- why; the audit trail
    decided_by TEXT NOT NULL DEFAULT 'human' CHECK (decided_by IN ('human','agent')),
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    UNIQUE (file_id, character_id, from_idx),
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    FOREIGN KEY (file_id) REFERENCES project_files(id) ON DELETE CASCADE,
    FOREIGN KEY (character_id) REFERENCES characters(id) ON DELETE CASCADE,
    FOREIGN KEY (phase_id) REFERENCES character_phases(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_cpb_file ON character_phase_boundaries(file_id, character_id, from_idx);
CREATE INDEX IF NOT EXISTS idx_cpb_project ON character_phase_boundaries(project_id);
```

### Column additions

```sql
ALTER TABLE segments ADD COLUMN speaker_raw TEXT;
ALTER TABLE segments ADD COLUMN speaker_id TEXT REFERENCES characters(id) ON DELETE SET NULL;
ALTER TABLE segments ADD COLUMN speaker_source TEXT;   -- 'parser' | 'alias' | 'manual'
ALTER TABLE segments ADD COLUMN phase_id TEXT REFERENCES character_phases(id) ON DELETE SET NULL;
ALTER TABLE segments ADD COLUMN phase_source TEXT;     -- 'boundary' | 'default' | 'manual'
CREATE INDEX IF NOT EXISTS idx_seg_speaker ON segments(speaker_id);
CREATE INDEX IF NOT EXISTS idx_seg_phase ON segments(phase_id);
CREATE INDEX IF NOT EXISTS idx_seg_unattributed ON segments(project_id, speaker_raw);

ALTER TABLE translation_units ADD COLUMN voice_character_key TEXT;
ALTER TABLE translation_units ADD COLUMN voice_phase_key TEXT;
CREATE INDEX IF NOT EXISTS idx_tu_voice ON translation_units(voice_character_key, voice_phase_key);
CREATE INDEX IF NOT EXISTS idx_tu_hash_voice
    ON translation_units(source_hash, voice_character_key, voice_phase_key);
```

Three deliberate omissions:

- **No `CHECK` on `speaker_source` / `phase_source`.** `ADD COLUMN` can carry a
  CHECK but it is not validated against existing rows, making the migrated
  schema subtly different from a fresh one. Enforce in Rust with an enum.
- **No `UNIQUE(character_id, phase_index)`.** It would make reordering phases
  impossible without a transient collision, and SQLite has no deferred UNIQUE.
  Ordering is advisory; sort by `(phase_index, name)`.
- **No FKs on the TU columns** — see locked decision 4.

## Where voice enters the match hierarchy

Let **Q** be the query scope derived from the segment being looked up
(`speaker_id` → `characters.key`, `phase_id` → `character_phases.key`), and
**T** the TU's `(voice_character_key, voice_phase_key)`.

| Condition | `VoiceScope::compare(Q, T)` |
|---|---|
| `T = (None, None)` | `Unscoped` — TU is voice-neutral |
| `Q.character = None` | `Unscoped` — segment has no speaker |
| characters equal, phases equal | `InScope` |
| characters equal, either phase `None` | `PhaseUnconfirmed` |
| otherwise | `OutOfScope` |

Effect per tier:

1. **102% / 101% context matches — untouched.** Identical surrounding source
   means the same scene, so they are in-voice by construction. Never inspected,
   never demoted. This alone keeps the highest-value tier identical for every
   existing project.
2. **100% exact** stays `Exact` iff the comparison is `InScope`,
   `PhaseUnconfirmed`, or `Unscoped`. If `OutOfScope` it becomes
   `TmMatchType::ExactOutOfVoice` scoring `100 - voice.out_of_scope_penalty`
   (85 by default), carrying `original_score: Some(100)`. **Demoted, not
   dropped** — the translator must still see that the words match; it just must
   not auto-apply.
3. **Fuzzy scores unchanged.** Only the tiebreak among equal scores changes:
   `InScope` before `Unscoped` before `OutOfScope`. The fuzzy candidate pool is
   *not* scope-filtered (see risk 10).
4. **Sort order** becomes ContextDouble < ContextSingle < Exact <
   ExactOutOfVoice < Fuzzy, so a cross-phase exact still surfaces near the top
   where it will be noticed.

### Backward compatibility — three independent guarantees

- **Data.** Every existing TU has NULL voice keys and every existing segment has
  NULL `speaker_id`, so rules 1 and 2 both fire and produce today's behavior.
- **Config.** `ProjectSettings.voice.enabled` defaults to `false`; when false the
  engine skips scope resolution entirely, not even issuing a query.
- **Test.** A gate asserts that with voice disabled, `find_matches` output is
  byte-identical to the pre-change implementation over a fixture corpus.

### Downstream code that must change with it

- `services::pretranslate::classify_match` currently keys on `score >= 100`; it
  must key on the match *type*, so an `ExactOutOfVoice` at 85 is never treated
  as exact. Same test exists in `cli/pretranslate.rs`.
- `services::tm_match::TmMatchQuery` gains optional `segment_id` and
  `voice_scope`; with neither, behavior is exactly today's.
- `auto_lock_100` must not fire on `ExactOutOfVoice`.

### Few-shot retrieval (the Milestone C hook, built now)

`services::voice::few_shot_examples` selects TUs matching the exact
`(character_key, phase_key)`, ranked by similarity, capped by
`voice.few_shot_count`. Falls back to same-character-any-phase only when
`allow_cross_phase_examples` is set. **Never falls back to unscoped TUs** — a
neutral example teaches neutral voice, the precise failure this feature exists
to prevent. Returning fewer than `n` examples is correct, not a bug.

## Speaker attribution

| Format | Verdict |
|---|---|
| **VTT** | Best target. `<v Speaker>` is standard and currently *thrown away* by `strip_vtt_tags`. |
| **CSV/TSV** | Highest real-world value — the dominant game-script deliverable is `ID, Speaker, JP, EN`. Parser is currently dead code; budget it as ~70% written. |
| **Generic script** | New `parser/script.rs` for `Name: text`, `【Name】text`, `Name「text」`. |
| **PO** | Opt-in; `msgctxt` often carries speaker and is already captured. |
| **XLIFF / SDLXLIFF** | Generic "map property key K to speaker" config only. |
| **Ren'Py** | Good target, deferred — needs a writer for round-trip. |
| Everything else | No speaker convention exists. |

The contract:

1. `ParsedSegment` gains `speaker: Option<String>`.
2. A parser records the **raw tag exactly as it appeared** — original script,
   original casing, trimmed only. No normalization, no alias resolution; doing
   those in the parser destroys the evidence.
3. **A parser never guesses.** No marker, a malformed marker, or a file mixing
   conventions all yield `None`. Ambiguity resolves to absence, always.
4. **Extraction is non-destructive.** Stripped prefixes are retained in
   `properties` so write-back is byte-identical. Round-trip fidelity is a gate.
5. At import, `speaker` → `segments.speaker_raw`, then alias resolution sets
   `speaker_id`. Fix the existing dropped-`properties` bug in the same commit.

Absent attribution is silent and behaves exactly as today. Present-but-unresolved
becomes a **work queue** ("12 unattributed speaker tags") with a bulk map-to-character
action; characters are never auto-created from tags by default. Genuinely
ambiguous tags like `???` are handled by `is_placeholder` characters that can be
rebound in bulk once the reveal lands.

## Task breakdown

`∥` marks steps that can run concurrently.

| # | Step | Depends on | Gate |
|---|---|---|---|
| B0 | Migration safety harness: build a v4 DB, populate it, migrate, assert every pre-existing row byte-identical and new columns NULL. Plus fresh-vs-migrated schema parity. Plus a spike confirming `ADD COLUMN ... REFERENCES` works under `PRAGMA foreign_keys = ON`. | — | Harness green against v4 before there is anything to prove |
| B1 | Migration 5 + `SCHEMA_SQL`. DDL only. | B0 | Harness green v4→v5; desktop app opens a **copy of a real user database** unchanged |
| B2 ∥ B1 | Models: `character.rs`, `sillytavern.rs`, `VoiceScope::compare`, additive fields, `ExactOutOfVoice` variant; mirror TS types | B0 | Unit tests covering all five rows of the comparison table; `npm run typecheck` |
| B3 | Repositories: `character_repo.rs`, `voice_repo.rs`; extend `segment_repo` and `tm_repo` | B1, B2 | Segment round-trips through bulk insert → list with all new fields intact |
| B4 | Voice service: boundaries + materializer | B3 | Boundaries at 100 and 400 stamp exactly [100,399]→P2 and [400,end]→P3; idempotent; `no_heuristic_phase_detection` test |
| B5 ∥ B4 | Character service, SillyTavern card import, legacy file ingest, export | B3 | A real V2 card imports; legacy card round-trips losslessly; second ingest is a no-op |
| B6 ∥ B4 | Voice-scoped matching in `tm_engine` + `tm_match` + `classify_match` | B3 | **The Miyako test** (below) |
| B7 ∥ B8 ∥ B9 | VTT speaker capture; CSV parser revival + `speaker_column`; generic script parser + PO opt-in | B2 | Round-trip fidelity per format; mixed-convention file yields `None`, not a guess |
| B10 | Import wiring + alias resolution; fix dropped `properties` | B4, B5, B7–B9 | Import VTT with `<v Miyako>`, add alias, re-resolve → `speaker_id` set on exactly those segments |
| B11 | TM write path carries scope | B3, B6 | Confirmed segment with speaker+phase yields a TU with the right keys |
| B12 ∥ B13 | Tauri commands + IPC; repoint existing `character_card_*` onto the DB service | B4, B5, B6, B10 | `npm run typecheck`; CharacterCardsView still works |
| B13 | CLI `voice` subcommand | B4, B5, B6, B10 | Scripted end-to-end: import script → 3 phases → 2 boundaries → cross-phase exact demoted |
| B14 | MCP voice tools | B13 | `tools/list` shows them with the "never inferred" language |
| B15 | Frontend: speaker chips, phase divider rows, boundary marking, `PhaseTimeline`, `exact_out_of_voice` badge | B12 | The full Miyako scenario operable in the editor |
| B16 | Docs | all | Review |

Critical path: B0 → B1 → B3 → B6 → B11. Widest parallel band: after B3.

**The Miyako test** (B6's gate): one TM holding the same source three times —
scoped to phase 1, scoped to phase 3, and unscoped. Assert that (a) a phase-3
segment gets `Exact` for the phase-3 TU and `ExactOutOfVoice` for the phase-1
TU, (b) a speakerless segment gets plain `Exact` for all three, and (c) with
`voice.enabled = false` the output is byte-identical to before.

## Risks

1. **Migration damages real user data.** Mitigated by being purely additive, by
   the B0 harness gating the merge, and by adding a versioned
   `backups/pre-v5-<timestamp>.db` snapshot taken whenever `current < SCHEMA_VERSION`
   — the existing startup backup keeps only 10 rotations and the app may restart
   several times before a problem surfaces.
2. **Fresh-vs-migrated schema divergence.** The dual-DDL idiom has already
   produced one (`translation_prompts.model_target` has a CHECK in migration 3
   but not in `SCHEMA_SQL`). Mitigated by the B0 parity test in CI.
3. **`ADD COLUMN ... REFERENCES` under FK enforcement** is legal only when the
   default is NULL. Ours are. Verify against the exact bundled SQLite version.
4. **The `character_cards` fork.** DB wins; `legacy_file_id` preserves the
   mapping; ingest is idempotent and marker-guarded; the files are copied, never
   deleted, so rollback is "revert the binary".
5. **ID format change (8-char → UUID)** may dangle
   `translation_prompts.character_card_ids` and `segment_revisions.character_card_id`.
   Verify first whether any real rows hold card ids — the revision path parses
   as UUID while file cards are short ids, so it likely always passed null.
6. **Silent behavior change for existing projects.** Three independent guards, above.
7. **New enum variant breaks exhaustive matches** — a feature. The compiler finds
   every site. **Do not add a `_ =>` arm anywhere.** TypeScript needs an explicit
   exhaustive-switch helper instead.
8. **Boundary anchors break on reimport.** `from_idx` is an ordinal, so an
   inserted line upstream silently moves a phase transition. Re-anchor via
   `from_segment_id` and `metadata.original_id`; where that fails, mark the
   boundary "needs re-anchoring" and exclude it from materialization until a
   human confirms. Never silently shift a boundary.
9. **Agents marking boundaries badly** — the drift risk relocated one level up
   rather than eliminated. `decided_by` is recorded, the tool description demands
   a justification, agent-marked boundaries render distinctly with one-click
   confirm, and every call reports its exact restamped range and is reversible.
10. **Fuzzy-scan cost.** `get_tus_for_fuzzy` already loads up to 100,000 TUs per
    lookup. Scope-filtering it could be a large win or a trap, if the in-scope
    corpus is too small to match anything. **Do not filter fuzzy by scope in
    Milestone B**; reorder equal scores only, and revisit with measurements.

## Open questions

- **`TmPenaltySettings` may be dead** — `tm_engine` sets `penalty_applied: None`
  on every path read so far. If penalties are actually applied in the frontend,
  the `ExactOutOfVoice` arithmetic belongs there too. Trace before B6.
- **Is there any automatic confirm→TM write path?** Only the explicit
  `add_tu_to_tm` was found. If there is none, B11 shrinks to two optional params.
- **Does `translation_prompts.character_card_ids` ever hold real ids?** If always
  `[]`, risk 5 evaporates.
