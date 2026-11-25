//! Database schema definitions.
//!
//! `SCHEMA_SQL` is the single DDL authority. It is applied on every open and
//! the database *converges* on it: tables through `CREATE TABLE IF NOT
//! EXISTS`, columns through a generated guarded `ALTER TABLE … ADD COLUMN` for
//! every declared column a live table lacks, indexes and triggers through
//! `IF NOT EXISTS`. `declared_schema()` is the machine-readable view the
//! convergence in `migrations.rs` derives those statements from; there is no
//! second list of columns anywhere.

use std::sync::LazyLock;

/// The declared schema. Every object here is created with `IF NOT EXISTS`, so
/// the batch is idempotent; columns are added to pre-existing tables by
/// convergence, which reads this text rather than a hand-kept list.
///
/// Two ordering rules the tokenizer relies on: a `CREATE TRIGGER` body runs
/// from `BEGIN` to `END;`, and a column definition is everything after the
/// column name up to the next top-level comma. Table-level constraints
/// (`PRIMARY KEY (…)`, `UNIQUE (…)`, `CHECK (…)`, `FOREIGN KEY …`) cannot be
/// added to an existing table and are not part of convergence.
pub const SCHEMA_SQL: &str = r#"
-- ============================================================
-- Translation Memories
-- ============================================================

CREATE TABLE IF NOT EXISTS translation_memories (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT,
    tm_type TEXT NOT NULL CHECK (tm_type IN ('master', 'project', 'reference', 'client')),
    source_lang TEXT NOT NULL,
    target_lang TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    modified_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    entry_count INTEGER NOT NULL DEFAULT 0,
    client_id TEXT,
    FOREIGN KEY (client_id) REFERENCES clients(id) ON DELETE SET NULL
);

CREATE INDEX IF NOT EXISTS idx_tm_langs ON translation_memories(source_lang, target_lang);
CREATE INDEX IF NOT EXISTS idx_tm_type ON translation_memories(tm_type);
CREATE INDEX IF NOT EXISTS idx_tm_client ON translation_memories(client_id);

-- ============================================================
-- Translation Units
-- ============================================================

CREATE TABLE IF NOT EXISTS translation_units (
    id TEXT PRIMARY KEY,
    tm_id TEXT NOT NULL,
    source_lang TEXT NOT NULL,
    target_lang TEXT NOT NULL,
    source TEXT NOT NULL,
    target TEXT NOT NULL,
    source_normalized TEXT NOT NULL,
    source_hash INTEGER NOT NULL,
    context_prev TEXT,
    context_next TEXT,
    context_prev_hash INTEGER,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    modified_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    last_used_at TEXT,
    usage_count INTEGER NOT NULL DEFAULT 0,
    created_by TEXT,
    origin TEXT,
    quality INTEGER CHECK (quality IS NULL OR (quality >= 1 AND quality <= 5)),
    metadata TEXT, -- JSON
    -- Voice model (v6): the portable keys a match is scoped against.
    voice_character_key TEXT,
    voice_phase_key TEXT,
    FOREIGN KEY (tm_id) REFERENCES translation_memories(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_tu_tm ON translation_units(tm_id);
CREATE INDEX IF NOT EXISTS idx_tu_hash ON translation_units(source_hash);
CREATE INDEX IF NOT EXISTS idx_tu_context_hash ON translation_units(context_prev_hash);
CREATE INDEX IF NOT EXISTS idx_tu_langs ON translation_units(source_lang, target_lang);
CREATE INDEX IF NOT EXISTS idx_tu_source ON translation_units(source_normalized);

-- Full-text search for concordance
CREATE VIRTUAL TABLE IF NOT EXISTS tu_fts USING fts5(
    source,
    target,
    content='translation_units',
    content_rowid='rowid'
);

-- Triggers to keep FTS in sync
CREATE TRIGGER IF NOT EXISTS tu_fts_insert AFTER INSERT ON translation_units BEGIN
    INSERT INTO tu_fts(rowid, source, target) VALUES (NEW.rowid, NEW.source, NEW.target);
END;

CREATE TRIGGER IF NOT EXISTS tu_fts_delete AFTER DELETE ON translation_units BEGIN
    INSERT INTO tu_fts(tu_fts, rowid, source, target) VALUES ('delete', OLD.rowid, OLD.source, OLD.target);
END;

CREATE TRIGGER IF NOT EXISTS tu_fts_update AFTER UPDATE ON translation_units BEGIN
    INSERT INTO tu_fts(tu_fts, rowid, source, target) VALUES ('delete', OLD.rowid, OLD.source, OLD.target);
    INSERT INTO tu_fts(rowid, source, target) VALUES (NEW.rowid, NEW.source, NEW.target);
END;

-- ============================================================
-- Glossaries
-- ============================================================

CREATE TABLE IF NOT EXISTS glossaries (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT,
    source_lang TEXT NOT NULL,
    target_lang TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    modified_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    entry_count INTEGER NOT NULL DEFAULT 0,
    subject TEXT,
    client_id TEXT,
    FOREIGN KEY (client_id) REFERENCES clients(id) ON DELETE SET NULL
);

CREATE INDEX IF NOT EXISTS idx_glossary_langs ON glossaries(source_lang, target_lang);

-- ============================================================
-- Glossary Entries
-- ============================================================

CREATE TABLE IF NOT EXISTS glossary_entries (
    id TEXT PRIMARY KEY,
    glossary_id TEXT NOT NULL,
    source_term TEXT NOT NULL,
    target_term TEXT NOT NULL,
    pos TEXT,
    status TEXT NOT NULL DEFAULT 'approved' CHECK (status IN ('approved', 'pending', 'deprecated', 'forbidden')),
    source_definition TEXT,
    target_definition TEXT,
    source_example TEXT,
    target_example TEXT,
    forbidden_terms TEXT, -- JSON array
    source_synonyms TEXT, -- JSON array
    target_synonyms TEXT, -- JSON array
    subject TEXT,
    notes TEXT,
    case_sensitive INTEGER NOT NULL DEFAULT 0,
    exact_match INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    modified_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    FOREIGN KEY (glossary_id) REFERENCES glossaries(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_ge_glossary ON glossary_entries(glossary_id);
CREATE INDEX IF NOT EXISTS idx_ge_source ON glossary_entries(source_term);

-- ============================================================
-- Projects
-- ============================================================

CREATE TABLE IF NOT EXISTS projects (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    source_lang TEXT NOT NULL,
    target_lang TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    modified_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    path TEXT NOT NULL,
    settings TEXT NOT NULL, -- JSON
    stats TEXT NOT NULL DEFAULT '{}', -- JSON
    client_id TEXT,
    FOREIGN KEY (client_id) REFERENCES clients(id) ON DELETE SET NULL
);

CREATE INDEX IF NOT EXISTS idx_project_client ON projects(client_id);

-- ============================================================
-- Project Files
-- ============================================================

CREATE TABLE IF NOT EXISTS project_files (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    filename TEXT NOT NULL,
    format TEXT NOT NULL,
    relative_path TEXT NOT NULL,
    imported_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    modified_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    stats TEXT NOT NULL DEFAULT '{}', -- JSON
    metadata TEXT NOT NULL DEFAULT '{}', -- parser metadata JSON
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_pf_project ON project_files(project_id);

-- ============================================================
-- Segments
-- ============================================================

CREATE TABLE IF NOT EXISTS segments (
    id TEXT PRIMARY KEY,
    file_id TEXT NOT NULL,
    project_id TEXT NOT NULL,
    idx INTEGER NOT NULL,
    source TEXT NOT NULL,
    target TEXT NOT NULL DEFAULT '',
    target_present INTEGER NOT NULL DEFAULT 0 CHECK (target_present IN (0, 1)),
    status TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'translated', 'reviewed', 'approved', 'rejected')),
    locked INTEGER NOT NULL DEFAULT 0,
    staged INTEGER NOT NULL DEFAULT 0,
    match_info TEXT, -- JSON
    notes TEXT, -- JSON array
    metadata TEXT, -- JSON
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    modified_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    modified_by TEXT,
    -- Voice model (v6). speaker_raw is the tag as the file carried it; the
    -- resolved character and phase, and how each was arrived at, sit beside it.
    speaker_raw TEXT,
    speaker_id TEXT REFERENCES characters(id) ON DELETE SET NULL,
    speaker_source TEXT,
    phase_id TEXT REFERENCES character_phases(id) ON DELETE SET NULL,
    phase_source TEXT,
    -- Optimistic-concurrency token (v8): every revision-checked write presents
    -- the value it read and fails if it has moved.
    edit_revision INTEGER NOT NULL DEFAULT 0 CHECK (edit_revision >= 0),
    CHECK (typeof(target) = 'text' AND (target_present = 1 OR target = '')),
    FOREIGN KEY (file_id) REFERENCES project_files(id) ON DELETE CASCADE,
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_seg_file ON segments(file_id);
CREATE INDEX IF NOT EXISTS idx_seg_project ON segments(project_id);
CREATE INDEX IF NOT EXISTS idx_seg_status ON segments(status);
CREATE INDEX IF NOT EXISTS idx_seg_file_idx ON segments(file_id, idx);
-- Voice-model indexes (v6). Convergence creates indexes only after every
-- declared column exists, so these are safe against a segments table that
-- predates the speaker columns.
CREATE INDEX IF NOT EXISTS idx_seg_speaker ON segments(speaker_id);
CREATE INDEX IF NOT EXISTS idx_seg_phase ON segments(phase_id);
CREATE INDEX IF NOT EXISTS idx_seg_unattributed ON segments(project_id, speaker_raw);
CREATE INDEX IF NOT EXISTS idx_tu_voice ON translation_units(voice_character_key, voice_phase_key);
CREATE INDEX IF NOT EXISTS idx_tu_hash_voice
    ON translation_units(source_hash, voice_character_key, voice_phase_key);

-- Target presence (v10): exact presence state for current rows, revision
-- history and durable drafts. Migration 10 validates these against the
-- live database and backfills the columns it finds newly added; the
-- definitions here are the ones it checks against.
CREATE TRIGGER IF NOT EXISTS validate_segments_target_presence_insert
    BEFORE INSERT ON segments
    WHEN typeof(NEW.target) <> 'text'
      OR typeof(NEW.target_present) <> 'integer'
      OR NEW.target_present NOT IN (0, 1)
      OR (NEW.target_present = 0 AND NEW.target <> '')
    BEGIN SELECT RAISE(ABORT, 'invalid segments target presence'); END;

CREATE TRIGGER IF NOT EXISTS validate_segments_target_presence_update
    BEFORE UPDATE OF target, target_present ON segments
    WHEN typeof(NEW.target) <> 'text'
      OR typeof(NEW.target_present) <> 'integer'
      OR NEW.target_present NOT IN (0, 1)
      OR (NEW.target_present = 0 AND NEW.target <> '')
    BEGIN SELECT RAISE(ABORT, 'invalid segments target presence'); END;

-- ============================================================
-- Clients
-- ============================================================

CREATE TABLE IF NOT EXISTS clients (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    email TEXT,
    notes TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    rate_per_word REAL,
    currency TEXT
);

-- ============================================================
-- Voice Profiles
-- ============================================================

CREATE TABLE IF NOT EXISTS voice_profiles (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT,
    tone_keywords TEXT, -- JSON array
    formality INTEGER NOT NULL DEFAULT 3 CHECK (formality >= 1 AND formality <= 5),
    audience TEXT,
    style_guidelines TEXT,
    examples TEXT, -- JSON array
    preferred_terms TEXT, -- JSON array
    avoided_terms TEXT, -- JSON array
    grammatical_person TEXT,
    voice_preference TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    modified_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now'))
);

-- ============================================================
-- Character Cards (SillyTavern format)
-- ============================================================

CREATE TABLE IF NOT EXISTS character_cards (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    name TEXT NOT NULL,
    data TEXT NOT NULL, -- JSON: the SillyTavern card payload, unknown keys included
    avatar_path TEXT,
    revision INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    modified_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    -- Schema 11: the narrative character and phase this card is the sheet of.
    -- SET NULL, not CASCADE: deleting a character or phase never destroys the
    -- card (its text, revisions and asset chain); the card is left without a
    -- character until it is given one again.
    character_id TEXT REFERENCES characters(id) ON DELETE SET NULL,
    phase_id TEXT REFERENCES character_phases(id) ON DELETE SET NULL,
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_cards_project ON character_cards(project_id);
CREATE INDEX IF NOT EXISTS idx_cards_character ON character_cards(character_id);
-- A phase has at most one card: "that phase's card" is always one row.
CREATE UNIQUE INDEX IF NOT EXISTS idx_cards_phase
    ON character_cards(phase_id) WHERE phase_id IS NOT NULL;

CREATE TABLE IF NOT EXISTS project_character_cards (
    project_id TEXT NOT NULL,
    character_card_id TEXT NOT NULL,
    PRIMARY KEY (project_id, character_card_id),
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    FOREIGN KEY (character_card_id) REFERENCES character_cards(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_project_character_cards_card
    ON project_character_cards(character_card_id);

CREATE TABLE IF NOT EXISTS character_card_revisions (
    card_id TEXT NOT NULL,
    revision INTEGER NOT NULL,
    data TEXT NOT NULL, -- JSON
    note TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    PRIMARY KEY (card_id, revision),
    FOREIGN KEY (card_id) REFERENCES character_cards(id) ON DELETE CASCADE
);

-- Speaker tags reach a card through character_aliases (schema 11); see
-- db::card_sheet::card_for_speaker_on.

-- Explicit, provider-agnostic rework requests. Never created implicitly.
CREATE TABLE IF NOT EXISTS rework_requests (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    segment_id TEXT NOT NULL,
    card_id TEXT NOT NULL,
    card_revision INTEGER NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'in_progress', 'done', 'dismissed')),
    assignee TEXT NOT NULL DEFAULT 'unassigned' CHECK (assignee IN ('unassigned', 'human', 'ai')),
    note TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    resolved_at TEXT,
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    FOREIGN KEY (segment_id) REFERENCES segments(id) ON DELETE CASCADE,
    FOREIGN KEY (card_id) REFERENCES character_cards(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_rework_project ON rework_requests(project_id, status);
CREATE UNIQUE INDEX IF NOT EXISTS idx_rework_open
    ON rework_requests(segment_id, card_id) WHERE status IN ('pending', 'in_progress');

-- A QA finding the translator or reviewer chose to ignore, with why
-- (`services::qa_review`, journey H-16). `finding_key` is the finding's
-- fingerprint over the rule, the spans, the message and the segment's source
-- and target text, so an override applies to the text it was made on: edit
-- the target and the finding is checked afresh.
CREATE TABLE IF NOT EXISTS qa_overrides (
    project_id TEXT NOT NULL,
    segment_id TEXT NOT NULL,
    finding_key TEXT NOT NULL,
    rule_id TEXT NOT NULL,
    reason TEXT NOT NULL CHECK (trim(reason) <> ''),
    actor_id TEXT NOT NULL,
    created_at TEXT NOT NULL,
    PRIMARY KEY (segment_id, finding_key),
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    FOREIGN KEY (segment_id) REFERENCES segments(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_qa_overrides_project ON qa_overrides(project_id);

-- ============================================================
-- Style References
-- ============================================================

CREATE TABLE IF NOT EXISTS style_references (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT,
    project_ids TEXT, -- JSON array
    tm_ids TEXT, -- JSON array
    max_examples INTEGER NOT NULL DEFAULT 5,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now'))
);

-- ============================================================
-- Project-TM Links
-- ============================================================

CREATE TABLE IF NOT EXISTS project_tm_links (
    project_id TEXT NOT NULL,
    tm_id TEXT NOT NULL,
    priority INTEGER NOT NULL DEFAULT 0,
    read_only INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (project_id, tm_id),
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    FOREIGN KEY (tm_id) REFERENCES translation_memories(id) ON DELETE CASCADE
);

-- ============================================================
-- Project-Glossary Links
-- ============================================================

CREATE TABLE IF NOT EXISTS project_glossary_links (
    project_id TEXT NOT NULL,
    glossary_id TEXT NOT NULL,
    priority INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (project_id, glossary_id),
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    FOREIGN KEY (glossary_id) REFERENCES glossaries(id) ON DELETE CASCADE
);

-- ============================================================
-- MT Provider Configs
-- ============================================================

CREATE TABLE IF NOT EXISTS mt_configs (
    id TEXT PRIMARY KEY,
    provider TEXT NOT NULL,
    api_key_encrypted TEXT,
    endpoint TEXT,
    model TEXT,
    enabled INTEGER NOT NULL DEFAULT 0,
    priority INTEGER NOT NULL DEFAULT 0,
    rate_limit INTEGER,
    settings TEXT -- JSON
);

-- ============================================================
-- Application Settings
-- ============================================================

CREATE TABLE IF NOT EXISTS app_settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now'))
);

-- A checkpoint (journey H-26): every line's target, presence and status in a
-- project at one moment, with the translator's note. Rolling back is a batch
-- operation, so it has its own undo.
CREATE TABLE IF NOT EXISTS project_checkpoints (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    note TEXT NOT NULL,
    created_at TEXT NOT NULL,
    lines_json TEXT NOT NULL,
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_project_checkpoints_project
    ON project_checkpoints(project_id, created_at);

-- ============================================================
-- Schema Version
-- ============================================================

-- What a one-shot data step did, kept so it can be read later
-- (`schema_report`). One row per step that writes a report.
CREATE TABLE IF NOT EXISTS schema_migration_reports (
    version INTEGER PRIMARY KEY,
    from_version INTEGER NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    report_json TEXT NOT NULL,
    report_text TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS schema_version (
    version INTEGER PRIMARY KEY,
    applied_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now'))
);

INSERT OR IGNORE INTO schema_version (version) VALUES (1);

CREATE TABLE IF NOT EXISTS restore_journal (
    restore_id TEXT PRIMARY KEY,
    token TEXT NOT NULL,
    project_id TEXT NOT NULL,
    destination TEXT NOT NULL,
    row_ids TEXT NOT NULL,
    state TEXT NOT NULL DEFAULT 'pending',
    publish_path TEXT,
    publish_state TEXT NOT NULL DEFAULT 'not_started'
);

-- ============================================================
-- Voice model (v6).
-- ============================================================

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

-- The ONLY authoritative record of where a narrative phase begins. Written
-- exclusively by services::voice::mark_phase_boundary; never inferred, never
-- derived from segment text. A boundary applies from from_idx onward until the
-- next boundary for the same character in the same file.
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

-- ============================================================
-- Versioned translation prompts (v7).
-- ============================================================

CREATE TABLE IF NOT EXISTS translation_prompts (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    version INTEGER NOT NULL DEFAULT 1,
    model_target TEXT, -- optional: target model/provider (e.g., "gpt-4", "ollama:llama3")
    system_prompt TEXT NOT NULL,
    user_template TEXT NOT NULL, -- placeholders: {source}, {target}, {character}, {context_before}, {context_after}
    character_card_ids TEXT NOT NULL DEFAULT '[]', -- JSON array of character card UUIDs
    parent_id TEXT, -- links to previous version
    is_deleted INTEGER NOT NULL DEFAULT 0, -- soft delete flag
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now')),
    FOREIGN KEY (parent_id) REFERENCES translation_prompts(id) ON DELETE SET NULL
);

CREATE INDEX IF NOT EXISTS idx_tp_name ON translation_prompts(name);
CREATE INDEX IF NOT EXISTS idx_tp_model_target ON translation_prompts(model_target);
CREATE INDEX IF NOT EXISTS idx_tp_parent ON translation_prompts(parent_id);
CREATE INDEX IF NOT EXISTS idx_tp_name_version ON translation_prompts(name, version);
CREATE INDEX IF NOT EXISTS idx_tp_deleted ON translation_prompts(is_deleted);

-- ============================================================
-- Segment revisions and the operation log (v8). segments.edit_revision
-- is declared on the segments table above.
-- ============================================================

CREATE TABLE IF NOT EXISTS segment_revisions (
    id TEXT PRIMARY KEY,
    segment_id TEXT NOT NULL,
    version INTEGER NOT NULL,
    target_text TEXT NOT NULL,
    target_present INTEGER NOT NULL DEFAULT 0 CHECK (target_present IN (0, 1)),
    source_type TEXT NOT NULL CHECK (source_type IN ('human', 'mt', 'refinement', 'import')),
    character_card_id TEXT,
    prompt_id TEXT,
    notes TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    created_by TEXT,
    operation_id TEXT,
    edit_revision INTEGER,
    CHECK (typeof(target_text) = 'text' AND (target_present = 1 OR target_text = '')),
    FOREIGN KEY (segment_id) REFERENCES segments(id) ON DELETE CASCADE,
    FOREIGN KEY (character_card_id) REFERENCES character_cards(id) ON DELETE SET NULL,
    FOREIGN KEY (prompt_id) REFERENCES translation_prompts(id) ON DELETE SET NULL
);

-- An abandoned development lineage shipped a same-named segment_revisions
-- table whose columns these indexes do not describe; convergence creates
-- them only once segment_id is present.
CREATE INDEX IF NOT EXISTS idx_sr_segment ON segment_revisions(segment_id);
CREATE UNIQUE INDEX IF NOT EXISTS idx_sr_segment_version_unique
    ON segment_revisions(segment_id, version);
CREATE INDEX IF NOT EXISTS idx_sr_character_card ON segment_revisions(character_card_id);
CREATE INDEX IF NOT EXISTS idx_sr_prompt ON segment_revisions(prompt_id);
CREATE INDEX IF NOT EXISTS idx_sr_source_type ON segment_revisions(source_type);
CREATE INDEX IF NOT EXISTS idx_sr_operation ON segment_revisions(operation_id);

CREATE TRIGGER IF NOT EXISTS validate_segment_revisions_target_presence_insert
    BEFORE INSERT ON segment_revisions
    WHEN typeof(NEW.target_text) <> 'text'
      OR typeof(NEW.target_present) <> 'integer'
      OR NEW.target_present NOT IN (0, 1)
      OR (NEW.target_present = 0 AND NEW.target_text <> '')
    BEGIN SELECT RAISE(ABORT, 'invalid segment revision target presence'); END;

CREATE TRIGGER IF NOT EXISTS validate_segment_revisions_target_presence_update
    BEFORE UPDATE OF target_text, target_present ON segment_revisions
    WHEN typeof(NEW.target_text) <> 'text'
      OR typeof(NEW.target_present) <> 'integer'
      OR NEW.target_present NOT IN (0, 1)
      OR (NEW.target_present = 0 AND NEW.target_text <> '')
    BEGIN SELECT RAISE(ABORT, 'invalid segment revision target presence'); END;

-- The durable audit trail behind every revision-checked edit: what was asked
-- for, what it changed, and what the caller was told.
CREATE TABLE IF NOT EXISTS operations (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    actor_id TEXT NOT NULL,
    request_schema INTEGER NOT NULL CHECK (request_schema > 0),
    request_sha256 TEXT NOT NULL,
    request_json TEXT NOT NULL,
    outcome_json TEXT NOT NULL,
    created_at TEXT NOT NULL,
    committed_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS operation_changes (
    operation_id TEXT NOT NULL,
    ordinal INTEGER NOT NULL CHECK (ordinal >= 0),
    entity_kind TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    before_revision INTEGER CHECK (before_revision IS NULL OR before_revision >= 0),
    after_revision INTEGER CHECK (after_revision IS NULL OR after_revision >= 0),
    before_json TEXT,
    after_json TEXT,
    PRIMARY KEY (operation_id, ordinal),
    FOREIGN KEY (operation_id) REFERENCES operations(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_operation_changes_entity
    ON operation_changes(entity_kind, entity_id);

CREATE TABLE IF NOT EXISTS edit_drafts (
    client_id TEXT NOT NULL,
    project_id TEXT NOT NULL,
    segment_id TEXT NOT NULL,
    base_revision INTEGER NOT NULL CHECK (base_revision >= 0),
    generation INTEGER NOT NULL CHECK (generation >= 0),
    latest_target TEXT NOT NULL,
    latest_target_present INTEGER NOT NULL DEFAULT 0 CHECK (latest_target_present IN (0, 1)),
    pending_operation_id TEXT,
    pending_generation INTEGER CHECK (
        pending_generation IS NULL OR pending_generation >= 0
    ),
    pending_request_json TEXT,
    state TEXT NOT NULL CHECK (
        state IN ('dirty', 'pending', 'failed', 'conflict')
    ),
    error_code TEXT,
    updated_at TEXT NOT NULL,
    CHECK (typeof(latest_target) = 'text' AND (latest_target_present = 1 OR latest_target = '')),
    PRIMARY KEY (client_id, segment_id)
);

CREATE INDEX IF NOT EXISTS idx_edit_drafts_project ON edit_drafts(project_id);

CREATE TRIGGER IF NOT EXISTS validate_edit_drafts_target_presence_insert
    BEFORE INSERT ON edit_drafts
    WHEN typeof(NEW.latest_target) <> 'text'
      OR typeof(NEW.latest_target_present) <> 'integer'
      OR NEW.latest_target_present NOT IN (0, 1)
      OR (NEW.latest_target_present = 0 AND NEW.latest_target <> '')
    BEGIN SELECT RAISE(ABORT, 'invalid edit draft target presence'); END;

CREATE TRIGGER IF NOT EXISTS validate_edit_drafts_target_presence_update
    BEFORE UPDATE OF latest_target, latest_target_present ON edit_drafts
    WHEN typeof(NEW.latest_target) <> 'text'
      OR typeof(NEW.latest_target_present) <> 'integer'
      OR NEW.latest_target_present NOT IN (0, 1)
      OR (NEW.latest_target_present = 0 AND NEW.latest_target <> '')
    BEGIN SELECT RAISE(ABORT, 'invalid edit draft target presence'); END;

-- ============================================================
-- Operation dispatch recovery ledger (v9). Fresh schema creation
-- deliberately leaves the provenance tables empty. Migration 9 alone
-- publishes the installation singleton and classifies pre-v9 operations.
-- ============================================================

CREATE TABLE IF NOT EXISTS operation_dispatches (
    operation_id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    kind TEXT NOT NULL,
    actor_id TEXT NOT NULL,
    request_schema INTEGER NOT NULL CHECK (request_schema > 0),
    request_sha256 TEXT NOT NULL,
    request_json TEXT NOT NULL,
    state TEXT NOT NULL CHECK (state IN ('pending', 'completed')),
    created_at TEXT NOT NULL,
    completed_at TEXT,
    acknowledged_at TEXT,
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    CHECK ((state = 'pending' AND completed_at IS NULL) OR
           (state = 'completed' AND completed_at IS NOT NULL)),
    CHECK (acknowledged_at IS NULL OR state = 'completed')
);

CREATE INDEX IF NOT EXISTS idx_operation_dispatches_recovery
    ON operation_dispatches(project_id, actor_id, acknowledged_at, created_at, operation_id);

CREATE TABLE IF NOT EXISTS operation_dispatch_legacy (
    operation_id TEXT PRIMARY KEY,
    FOREIGN KEY (operation_id) REFERENCES operations(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS operation_dispatch_meta (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    installed_schema INTEGER NOT NULL CHECK (installed_schema = 9)
);

-- ============================================================
-- Byron kits (read-only import). HouseCat never writes into a `.byron`
-- folder; these tables are HouseCat's own record of what it read.
--
-- New tables only, all `IF NOT EXISTS`, so `Database::new` replaying this
-- script creates them on an existing database without a version bump.
-- =====================================================
-- One row per kit imported into a project. `tree_sha256` is the hash of the
-- kit folder (relative paths and file bytes) taken before the import and
-- checked again after it: the proof that the import wrote nothing there.
CREATE TABLE IF NOT EXISTS byron_kits (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    kit_path TEXT NOT NULL,
    label TEXT NOT NULL,
    scope_json TEXT NOT NULL,
    generator TEXT NOT NULL,
    tree_sha256 TEXT NOT NULL,
    glossary_id TEXT,
    imported_at TEXT NOT NULL,
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_byron_kits_project ON byron_kits(project_id, imported_at);

-- The Byron chunk a segment was created from. The chunk id is Byron's and is
-- only ever copied from `byron_formats::kit::read_kit`, never recomputed.
CREATE TABLE IF NOT EXISTS byron_segment_chunks (
    segment_id TEXT PRIMARY KEY,
    kit_id TEXT NOT NULL,
    chunk_id TEXT NOT NULL,
    position TEXT NOT NULL,
    scene_id TEXT NOT NULL,
    FOREIGN KEY (segment_id) REFERENCES segments(id) ON DELETE CASCADE,
    FOREIGN KEY (kit_id) REFERENCES byron_kits(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_byron_segment_chunks_chunk ON byron_segment_chunks(chunk_id);
CREATE INDEX IF NOT EXISTS idx_byron_segment_chunks_kit ON byron_segment_chunks(kit_id);

-- The kit's facts and entities as delivered, for the reference panel and so
-- a note on a fact can carry the fingerprint of the fact the translator saw.
CREATE TABLE IF NOT EXISTS byron_kit_records (
    kit_id TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('entity', 'alias', 'fact')),
    record_id TEXT NOT NULL,
    row_json TEXT NOT NULL,
    fingerprint TEXT,
    PRIMARY KEY (kit_id, kind, record_id),
    FOREIGN KEY (kit_id) REFERENCES byron_kits(id) ON DELETE CASCADE
);

-- A translator's note for the author, keyed by Byron fact id or chunk id.
-- Notes are immutable: changing one means deleting it and adding a new one
-- with a new id, because Byron refuses a file that reuses an id with
-- different content.
CREATE TABLE IF NOT EXISTS byron_notes (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    kit_id TEXT NOT NULL,
    target_kind TEXT NOT NULL CHECK (target_kind IN ('fact', 'chunk')),
    target_id TEXT NOT NULL,
    note TEXT NOT NULL,
    segment_id TEXT,
    position TEXT,
    excerpt TEXT,
    fact_fingerprint TEXT,
    created_at TEXT NOT NULL,
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    FOREIGN KEY (kit_id) REFERENCES byron_kits(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_byron_notes_project ON byron_notes(project_id, created_at, id);

-- ============================================================
-- Archive successor storage (L14-04). Retained history for the next
-- archive format: preserved originals, asset generations, per-project
-- owner-event chains and operation provenance. None of these relations
-- carries a foreign key to a live row: history must survive deletion of
-- the rows it describes (contract M1, survive-deletion rule). IDs are
-- canonical lowercase non-nil UUIDs; digests are 64 lowercase hex chars.
-- ============================================================

-- One row per retained document epoch. `role` is current or historical
-- with at most one current epoch per file; the epoch is stored as its
-- tagged kind and value so (file, kind, value) can be unique.
CREATE TABLE IF NOT EXISTS preserved_documents (
    record_id TEXT PRIMARY KEY CHECK (record_id GLOB '????????-????-????-????-????????????' AND record_id NOT GLOB '*[^0-9a-f-]*' AND record_id <> '00000000-0000-0000-0000-000000000000'),
    file_id TEXT NOT NULL CHECK (file_id GLOB '????????-????-????-????-????????????' AND file_id NOT GLOB '*[^0-9a-f-]*' AND file_id <> '00000000-0000-0000-0000-000000000000'),
    project_id TEXT NOT NULL CHECK (project_id GLOB '????????-????-????-????-????????????' AND project_id NOT GLOB '*[^0-9a-f-]*' AND project_id <> '00000000-0000-0000-0000-000000000000'),
    role TEXT NOT NULL CHECK (role IN ('current', 'historical')),
    format_profile TEXT NOT NULL CHECK (format_profile IN ('docx_preserved_v1', 'sdlxliff12_preserved_v1')),
    document_epoch_kind TEXT NOT NULL CHECK (document_epoch_kind IN ('uuid', 'revision')),
    document_epoch_value TEXT NOT NULL CHECK (document_epoch_value <> ''),
    original_generation TEXT NOT NULL CHECK (original_generation GLOB '????????-????-????-????-????????????' AND original_generation NOT GLOB '*[^0-9a-f-]*' AND original_generation <> '00000000-0000-0000-0000-000000000000'),
    artifact_relative_path TEXT NOT NULL CHECK (artifact_relative_path <> ''),
    original_bytes INTEGER NOT NULL CHECK (original_bytes >= 0),
    original_sha256 TEXT NOT NULL CHECK (length(original_sha256) = 64 AND original_sha256 NOT GLOB '*[^0-9a-f]*'),
    unit_manifest_sha256 TEXT NOT NULL CHECK (length(unit_manifest_sha256) = 64 AND unit_manifest_sha256 NOT GLOB '*[^0-9a-f]*'),
    source_binding_manifest TEXT NOT NULL CHECK (json_valid(source_binding_manifest)),
    UNIQUE (file_id, document_epoch_kind, document_epoch_value)
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_preserved_documents_current
    ON preserved_documents(file_id) WHERE role = 'current';
CREATE INDEX IF NOT EXISTS idx_preserved_documents_project
    ON preserved_documents(project_id, file_id);

-- One row per immutable asset generation. The key is the logical triple
-- plus generation; at most one generation per triple is current. Bytes
-- live at <data_dir>/<storage_relative_path>, content-addressed under the
-- project that committed them, and are never rewritten in place.
CREATE TABLE IF NOT EXISTS asset_versions (
    owner_project_id TEXT NOT NULL CHECK (owner_project_id GLOB '????????-????-????-????-????????????' AND owner_project_id NOT GLOB '*[^0-9a-f-]*' AND owner_project_id <> '00000000-0000-0000-0000-000000000000'),
    owner_table TEXT NOT NULL CHECK (owner_table IN ('project_files', 'character_cards', 'preserved_documents')),
    owner_row_id TEXT NOT NULL CHECK (owner_row_id GLOB '????????-????-????-????-????????????' AND owner_row_id NOT GLOB '*[^0-9a-f-]*' AND owner_row_id <> '00000000-0000-0000-0000-000000000000'),
    kind TEXT NOT NULL CHECK (kind IN ('project_file_source', 'character_card_avatar', 'preserved_document_original')),
    generation TEXT NOT NULL CHECK (generation GLOB '????????-????-????-????-????????????' AND generation NOT GLOB '*[^0-9a-f-]*' AND generation <> '00000000-0000-0000-0000-000000000000'),
    role TEXT NOT NULL CHECK (role IN ('current', 'historical')),
    storage_relative_path TEXT NOT NULL CHECK (storage_relative_path <> ''),
    bytes INTEGER NOT NULL CHECK (bytes >= 0),
    sha256 TEXT NOT NULL CHECK (length(sha256) = 64 AND sha256 NOT GLOB '*[^0-9a-f]*'),
    PRIMARY KEY (owner_table, owner_row_id, kind, generation),
    CHECK ((owner_table = 'project_files' AND kind = 'project_file_source')
        OR (owner_table = 'character_cards' AND kind = 'character_card_avatar')
        OR (owner_table = 'preserved_documents' AND kind = 'preserved_document_original'))
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_asset_versions_current
    ON asset_versions(owner_table, owner_row_id, kind) WHERE role = 'current';
CREATE INDEX IF NOT EXISTS idx_asset_versions_project
    ON asset_versions(owner_project_id);

-- The per-project, per-owner event chain that proves ownership of every
-- ordinary asset generation. `previous_event_id` is unique, so a chain
-- cannot fork; (project, owner, sequence) is unique, so it cannot gap
-- silently. Row snapshots, asset keys, the witness, draft keys, retention
-- references and evidence are the contract's JSON objects, stored as text.
CREATE TABLE IF NOT EXISTS asset_owner_events (
    event_id TEXT PRIMARY KEY CHECK (event_id GLOB '????????-????-????-????-????????????' AND event_id NOT GLOB '*[^0-9a-f-]*' AND event_id <> '00000000-0000-0000-0000-000000000000'),
    project_id TEXT NOT NULL CHECK (project_id GLOB '????????-????-????-????-????????????' AND project_id NOT GLOB '*[^0-9a-f-]*' AND project_id <> '00000000-0000-0000-0000-000000000000'),
    owner_table TEXT NOT NULL CHECK (owner_table IN ('project_files', 'character_cards')),
    owner_row_id TEXT NOT NULL CHECK (owner_row_id GLOB '????????-????-????-????-????????????' AND owner_row_id NOT GLOB '*[^0-9a-f-]*' AND owner_row_id <> '00000000-0000-0000-0000-000000000000'),
    sequence INTEGER NOT NULL CHECK (sequence >= 0),
    previous_event_id TEXT CHECK (previous_event_id IS NULL OR (previous_event_id GLOB '????????-????-????-????-????????????' AND previous_event_id NOT GLOB '*[^0-9a-f-]*' AND previous_event_id <> '00000000-0000-0000-0000-000000000000')),
    action TEXT NOT NULL CHECK (action IN ('adopt', 'attach', 'replace', 'remove_asset', 'delete', 'share', 'update', 'transfer')),
    before_row TEXT CHECK (before_row IS NULL OR json_type(before_row) = 'object'),
    after_row TEXT CHECK (after_row IS NULL OR json_type(after_row) = 'object'),
    before_asset TEXT CHECK (before_asset IS NULL OR json_type(before_asset) = 'object'),
    after_asset TEXT CHECK (after_asset IS NULL OR json_type(after_asset) = 'object'),
    project_witness TEXT NOT NULL CHECK (json_type(project_witness) = 'object'),
    retained_draft_keys TEXT NOT NULL DEFAULT '[]' CHECK (json_type(retained_draft_keys) = 'array'),
    retention_references TEXT NOT NULL DEFAULT '[]' CHECK (json_type(retention_references) = 'array'),
    recorded_at TEXT NOT NULL,
    evidence_origin TEXT NOT NULL CHECK (evidence_origin IN ('service', 'verified_legacy_evidence', 'operator_attestation')),
    evidence TEXT NOT NULL DEFAULT '[]' CHECK (json_type(evidence) = 'array'),
    UNIQUE (project_id, owner_table, owner_row_id, sequence),
    UNIQUE (previous_event_id),
    CHECK ((sequence = 0 AND previous_event_id IS NULL) OR (sequence > 0 AND previous_event_id IS NOT NULL)),
    CHECK (before_row IS NOT NULL OR after_row IS NOT NULL)
);

CREATE INDEX IF NOT EXISTS idx_asset_owner_events_chain
    ON asset_owner_events(project_id, owner_table, owner_row_id, sequence);
CREATE INDEX IF NOT EXISTS idx_asset_owner_events_owner
    ON asset_owner_events(owner_table, owner_row_id);

-- Append-only project-scope decisions for operations. Deliberately no
-- foreign key to operations: provenance outlives the operation and its
-- project (contract M1). Each decision after the first supersedes exactly
-- the previous one, forming one acyclic chain per operation.
CREATE TABLE IF NOT EXISTS operation_project_provenance (
    decision_id TEXT PRIMARY KEY CHECK (decision_id GLOB '????????-????-????-????-????????????' AND decision_id NOT GLOB '*[^0-9a-f-]*' AND decision_id <> '00000000-0000-0000-0000-000000000000'),
    operation_id TEXT NOT NULL CHECK (operation_id GLOB '????????-????-????-????-????????????' AND operation_id NOT GLOB '*[^0-9a-f-]*' AND operation_id <> '00000000-0000-0000-0000-000000000000'),
    decision_sequence INTEGER NOT NULL CHECK (decision_sequence >= 0),
    supersedes_decision_id TEXT CHECK (supersedes_decision_id IS NULL OR (supersedes_decision_id GLOB '????????-????-????-????-????????????' AND supersedes_decision_id NOT GLOB '*[^0-9a-f-]*' AND supersedes_decision_id <> '00000000-0000-0000-0000-000000000000')),
    classification TEXT NOT NULL CHECK (json_type(classification) = 'object'),
    kind TEXT NOT NULL CHECK (kind <> ''),
    request_schema INTEGER NOT NULL CHECK (request_schema > 0),
    actor_id TEXT NOT NULL CHECK (actor_id <> ''),
    request_sha256 TEXT NOT NULL CHECK (length(request_sha256) = 64 AND request_sha256 NOT GLOB '*[^0-9a-f]*'),
    document_context TEXT NOT NULL CHECK (json_type(document_context) = 'object'),
    evidence_origin TEXT NOT NULL CHECK (evidence_origin IN ('service', 'verified_legacy_evidence', 'operator_attestation')),
    evidence_references TEXT NOT NULL DEFAULT '[]' CHECK (json_type(evidence_references) = 'array'),
    decided_by TEXT NOT NULL CHECK (decided_by <> ''),
    decided_at TEXT NOT NULL,
    UNIQUE (operation_id, decision_sequence),
    UNIQUE (supersedes_decision_id),
    CHECK ((decision_sequence = 0 AND supersedes_decision_id IS NULL) OR (decision_sequence > 0 AND supersedes_decision_id IS NOT NULL))
);

CREATE INDEX IF NOT EXISTS idx_operation_project_provenance_operation
    ON operation_project_provenance(operation_id, decision_sequence);

-- Immutable source witness of one draft generation (L14-06, contract
-- `draft_source_contexts`). The identity is exactly the draft client's own
-- client_id codec plus project, segment and generation; `binding` is the
-- typed JSON object of exactly three kinds. Deliberately no foreign keys:
-- the row must outlive its segment, file and draft so retained history can
-- still select it. Text/presence use the successor pair codec.
CREATE TABLE IF NOT EXISTS draft_source_contexts (
    client_id TEXT NOT NULL CHECK (client_id <> ''),
    project_id TEXT NOT NULL CHECK (project_id GLOB '????????-????-????-????-????????????' AND project_id NOT GLOB '*[^0-9a-f-]*' AND project_id <> '00000000-0000-0000-0000-000000000000'),
    segment_id TEXT NOT NULL CHECK (segment_id GLOB '????????-????-????-????-????????????' AND segment_id NOT GLOB '*[^0-9a-f-]*' AND segment_id <> '00000000-0000-0000-0000-000000000000'),
    generation INTEGER NOT NULL CHECK (generation >= 0),
    file_id TEXT NOT NULL CHECK (file_id GLOB '????????-????-????-????-????????????' AND file_id NOT GLOB '*[^0-9a-f-]*' AND file_id <> '00000000-0000-0000-0000-000000000000'),
    base_revision INTEGER NOT NULL CHECK (base_revision >= 0),
    latest_target TEXT NOT NULL,
    latest_target_present INTEGER NOT NULL CHECK (latest_target_present IN (0, 1)),
    binding TEXT NOT NULL CHECK (json_type(binding) = 'object' AND json_extract(binding, '$.kind') IN ('plain', 'preserved', 'legacy_unbound')),
    captured_at TEXT NOT NULL,
    PRIMARY KEY (client_id, project_id, segment_id, generation),
    CHECK (typeof(latest_target) = 'text' AND (latest_target_present = 1 OR latest_target = ''))
);

CREATE INDEX IF NOT EXISTS idx_draft_source_contexts_file
    ON draft_source_contexts(project_id, file_id);

-- ============================================================
-- Workspace admission record (L14-05). The durable half of the
-- cross-process admission barrier a successor restore runs under: one
-- installation-owned row carrying the workspace identity, the opaque
-- ready epoch new work is admitted under, and the restore whose
-- publication is pending (NULL when none). It is created explicitly by the
-- successor restore under the exclusive gate, never by an ordinary entry
-- point, and is never a project archive member. Its transactional
-- durability boundary is the restore journal's.
-- ============================================================

CREATE TABLE IF NOT EXISTS workspace_admission (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    workspace_id TEXT NOT NULL CHECK (workspace_id GLOB '????????-????-????-????-????????????' AND workspace_id NOT GLOB '*[^0-9a-f-]*' AND workspace_id <> '00000000-0000-0000-0000-000000000000'),
    ready_epoch TEXT NOT NULL CHECK (ready_epoch GLOB '????????-????-????-????-????????????' AND ready_epoch NOT GLOB '*[^0-9a-f-]*' AND ready_epoch <> '00000000-0000-0000-0000-000000000000'),
    pending_restore_id TEXT CHECK (pending_restore_id IS NULL OR pending_restore_id <> '')
);

-- ============================================================
-- Editable document variants (L08-04, from the frozen L08 variant
-- contract). A plural form, an ICU branch or a typed JSON leaf is an
-- addressable thing a translator edits: it has a persistent identity, a
-- selector, a revision, a receipt and a conflict rule. A form held only in
-- `SegmentMetadata.properties` has none of those and is not editable
-- support.
-- ============================================================

-- One row per HouseCat unit that has explicit variants. `unit_id` **is** the
-- segment's own UUID: a unit is not a second identity for a segment, it is
-- the structure a segment already has, made addressable. Everything the
-- contract's `DocumentUnit` names that `segments` already carries — file,
-- project, source, common metadata — is read from the segment row and is
-- deliberately not duplicated here.
--
-- `format_identity` is the immutable external-structure witness used by
-- import and reconciliation, never by an edit request. It is stored as its
-- typed kind plus a JSON object, not a concatenated string, because a PO
-- gettext key's components (msgctxt, msgid, msgid_plural) can contain any
-- delimiter one would choose.
--
-- `source_epoch` guards source/template/structure changes only. It is
-- advanced by import and reconciliation, never by a variant edit, which is
-- what lets two translators edit two forms of the same unit at once.
CREATE TABLE IF NOT EXISTS document_units (
    unit_id TEXT PRIMARY KEY CHECK (unit_id GLOB '????????-????-????-????-????????????' AND unit_id NOT GLOB '*[^0-9a-f-]*' AND unit_id <> '00000000-0000-0000-0000-000000000000'),
    file_id TEXT NOT NULL CHECK (file_id GLOB '????????-????-????-????-????????????' AND file_id NOT GLOB '*[^0-9a-f-]*' AND file_id <> '00000000-0000-0000-0000-000000000000'),
    format_identity_kind TEXT NOT NULL CHECK (format_identity_kind IN ('po_gettext', 'json_pointer', 'opaque')),
    format_identity TEXT NOT NULL CHECK (json_type(format_identity) = 'object'),
    source_epoch INTEGER NOT NULL DEFAULT 0 CHECK (source_epoch >= 0),
    FOREIGN KEY (unit_id) REFERENCES segments(id) ON DELETE CASCADE,
    FOREIGN KEY (file_id) REFERENCES project_files(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_document_units_file ON document_units(file_id);

-- One row per editable form. The selector is stored as its typed kind plus
-- a JSON object for the same reason `format_identity` is: an ICU branch
-- selector carries a free-text argument name, and a JSON pointer carries
-- escaped tokens.
--
-- `content_text IS NULL` marks **the projected variant** — the one legacy
-- single-string callers see as `Segment.target`. Its text, its presence and
-- its revision live in the `segments` row (`target`, `target_present`,
-- `edit_revision`) and nowhere else, so `Segment.target` is a projection of
-- this model rather than a second authority that can drift from it. Every
-- other variant stores its own text and its own revision here. The partial
-- unique index below allows at most one projected variant per unit.
--
-- Absence is one level down from the target presence pair and is expressed
-- structurally: a PO form the file never wrote has **no row**, and a form
-- written as `msgstr[N] ""` has a row whose text is empty. Nothing
-- synthesizes a row for an absent index, and index order is never identity.
CREATE TABLE IF NOT EXISTS document_variants (
    variant_id TEXT PRIMARY KEY CHECK (variant_id GLOB '????????-????-????-????-????????????' AND variant_id NOT GLOB '*[^0-9a-f-]*' AND variant_id <> '00000000-0000-0000-0000-000000000000'),
    unit_id TEXT NOT NULL CHECK (unit_id GLOB '????????-????-????-????-????????????' AND unit_id NOT GLOB '*[^0-9a-f-]*' AND unit_id <> '00000000-0000-0000-0000-000000000000'),
    selector_kind TEXT NOT NULL CHECK (selector_kind IN ('singular', 'po_plural_index', 'icu_branch', 'json_pointer')),
    selector TEXT NOT NULL CHECK (json_type(selector) = 'object'),
    display_order INTEGER NOT NULL CHECK (display_order >= 0),
    content_text TEXT CHECK (content_text IS NULL OR typeof(content_text) = 'text'),
    inline_codes TEXT CHECK (inline_codes IS NULL OR json_valid(inline_codes)),
    revision INTEGER CHECK (revision IS NULL OR revision >= 0),
    CHECK ((content_text IS NULL AND revision IS NULL) OR (content_text IS NOT NULL AND revision IS NOT NULL)),
    FOREIGN KEY (unit_id) REFERENCES document_units(unit_id) ON DELETE CASCADE
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_document_variants_selector
    ON document_variants(unit_id, selector_kind, selector);
CREATE UNIQUE INDEX IF NOT EXISTS idx_document_variants_projection
    ON document_variants(unit_id) WHERE content_text IS NULL;
CREATE INDEX IF NOT EXISTS idx_document_variants_unit
    ON document_variants(unit_id, display_order);

-- The aggregate observation a reader uses to see a coherent file. It moves
-- after any committed variant mutation and is deliberately **not** an
-- expected-revision write guard: only the per-variant revision and the
-- unit's source epoch guard a write.
CREATE TABLE IF NOT EXISTS document_file_snapshots (
    file_id TEXT PRIMARY KEY CHECK (file_id GLOB '????????-????-????-????-????????????' AND file_id NOT GLOB '*[^0-9a-f-]*' AND file_id <> '00000000-0000-0000-0000-000000000000'),
    snapshot_revision INTEGER NOT NULL DEFAULT 0 CHECK (snapshot_revision >= 0),
    FOREIGN KEY (file_id) REFERENCES project_files(id) ON DELETE CASCADE
);
"#;

/// Current schema version. It refuses a database written by a newer build and
/// keys the few ordered *data* steps that remain in `migrations.rs`; it no
/// longer implies anything about which columns a database has.
pub const SCHEMA_VERSION: i32 = 11;

// ============================================================================
// Machine-readable view of SCHEMA_SQL
// ============================================================================

/// One statement of `SCHEMA_SQL`, verbatim, with what it declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclaredStatement {
    /// The statement text exactly as it appears in the source (comments
    /// inside it included), terminated by its semicolon.
    pub sql: String,
    pub object: DeclaredObject,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeclaredObject {
    Table {
        name: String,
        columns: Vec<DeclaredColumn>,
    },
    VirtualTable {
        name: String,
    },
    Index {
        name: String,
        table: String,
    },
    Trigger {
        name: String,
        table: String,
    },
    /// A seed row (`INSERT OR IGNORE …`).
    Insert,
}

/// A column as `SCHEMA_SQL` declares it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclaredColumn {
    pub name: String,
    /// `name type constraints…`, comment-free, ready to follow `ADD COLUMN`.
    pub definition: String,
    /// Why SQLite could not `ALTER TABLE … ADD COLUMN` this definition, if it
    /// could not: a `PRIMARY KEY` or `UNIQUE` column, `NOT NULL` without a
    /// default, a parenthesised or `CURRENT_*` default, a `REFERENCES` with a
    /// non-NULL default, or a generated column.
    pub unaddable: Option<&'static str>,
}

impl DeclaredColumn {
    pub fn is_addable(&self) -> bool {
        self.unaddable.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclaredSchema {
    pub statements: Vec<DeclaredStatement>,
}

impl DeclaredSchema {
    pub fn tables(&self) -> impl Iterator<Item = (&str, &[DeclaredColumn], &str)> {
        self.statements.iter().filter_map(|s| match &s.object {
            DeclaredObject::Table { name, columns } => Some((name.as_str(), columns.as_slice(), s.sql.as_str())),
            _ => None,
        })
    }

    pub fn table(&self, name: &str) -> Option<&DeclaredStatement> {
        self.statements.iter().find(|s| {
            matches!(&s.object, DeclaredObject::Table { name: n, .. } if n.eq_ignore_ascii_case(name))
        })
    }

    pub fn index(&self, name: &str) -> Option<&DeclaredStatement> {
        self.statements.iter().find(|s| {
            matches!(&s.object, DeclaredObject::Index { name: n, .. } if n.eq_ignore_ascii_case(name))
        })
    }

    pub fn trigger(&self, name: &str) -> Option<&DeclaredStatement> {
        self.statements.iter().find(|s| {
            matches!(&s.object, DeclaredObject::Trigger { name: n, .. } if n.eq_ignore_ascii_case(name))
        })
    }

    pub fn column(&self, table: &str, column: &str) -> Option<&DeclaredColumn> {
        self.tables()
            .find(|(name, _, _)| name.eq_ignore_ascii_case(table))
            .and_then(|(_, columns, _)| columns.iter().find(|c| c.name.eq_ignore_ascii_case(column)))
    }
}

static DECLARED: LazyLock<Result<DeclaredSchema, String>> = LazyLock::new(|| parse_schema(SCHEMA_SQL));

/// `SCHEMA_SQL`, parsed once. An `Err` means `SCHEMA_SQL` uses a construct
/// the tokenizer does not understand; `schema_sql_parses` fails on it.
pub fn declared_schema() -> Result<&'static DeclaredSchema, String> {
    DECLARED.as_ref().map_err(Clone::clone)
}

// ---- tokenizer -------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Word,
    Literal,
    Punct,
}

#[derive(Debug, Clone)]
struct Token<'a> {
    kind: Kind,
    text: &'a str,
    start: usize,
    end: usize,
    line: usize,
}

impl Token<'_> {
    fn is_word(&self, keyword: &str) -> bool {
        self.kind == Kind::Word && self.text.eq_ignore_ascii_case(keyword)
    }
    fn is_punct(&self, c: char) -> bool {
        self.kind == Kind::Punct && self.text.chars().next() == Some(c)
    }
}

/// Split SQL into tokens, dropping comments. Quoted regions (`'…'`, `"…"`,
/// `` `…` ``, `[…]`) are single tokens with their delimiters.
fn tokenize(src: &str) -> Result<Vec<Token<'_>>, String> {
    let bytes = src.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;
    let mut line = 1;
    while i < bytes.len() {
        let c = bytes[i] as char;
        if c == '\n' {
            line += 1;
            i += 1;
        } else if c.is_ascii_whitespace() {
            i += 1;
        } else if c == '-' && bytes.get(i + 1) == Some(&b'-') {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
        } else if c == '/' && bytes.get(i + 1) == Some(&b'*') {
            let start_line = line;
            i += 2;
            loop {
                if i + 1 >= bytes.len() {
                    return Err(format!("line {start_line}: unterminated block comment"));
                }
                if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    i += 2;
                    break;
                }
                if bytes[i] == b'\n' {
                    line += 1;
                }
                i += 1;
            }
        } else if matches!(c, '\'' | '"' | '`' | '[') {
            let close = if c == '[' { b']' } else { c as u8 };
            let start = i;
            i += 1;
            loop {
                if i >= bytes.len() {
                    return Err(format!("line {line}: unterminated quoted region"));
                }
                if bytes[i] == b'\n' {
                    line += 1;
                }
                if bytes[i] == close {
                    if close != b']' && bytes.get(i + 1) == Some(&close) {
                        i += 2;
                        continue;
                    }
                    i += 1;
                    break;
                }
                i += 1;
            }
            let kind = if c == '\'' { Kind::Literal } else { Kind::Word };
            tokens.push(Token { kind, text: &src[start..i], start, end: i, line });
        } else if c.is_ascii_alphanumeric() || c == '_' {
            let start = i;
            while i < bytes.len() && ((bytes[i] as char).is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'$') {
                i += 1;
            }
            let kind = if c.is_ascii_digit() { Kind::Literal } else { Kind::Word };
            tokens.push(Token { kind, text: &src[start..i], start, end: i, line });
        } else if c.is_ascii() {
            tokens.push(Token { kind: Kind::Punct, text: &src[i..i + 1], start: i, end: i + 1, line });
            i += 1;
        } else {
            return Err(format!("line {line}: unexpected character {c:?} outside a quoted region"));
        }
    }
    Ok(tokens)
}

/// Rebuild text from tokens: comments gone, any gap collapsed to one space,
/// adjacent tokens kept adjacent (so `<>` and `strftime(` survive intact).
fn render(src: &str, tokens: &[Token<'_>]) -> String {
    let mut out = String::new();
    for (index, token) in tokens.iter().enumerate() {
        if index > 0 && tokens[index - 1].end != token.start {
            let gap = &src[tokens[index - 1].end..token.start];
            if !gap.is_empty() {
                out.push(' ');
            }
        }
        out.push_str(token.text);
    }
    out
}

fn unquote(name: &str) -> String {
    let n = name.len();
    if n >= 2 {
        let first = name.as_bytes()[0];
        let last = name.as_bytes()[n - 1];
        if (first == b'"' && last == b'"') || (first == b'`' && last == b'`') || (first == b'[' && last == b']') {
            return name[1..n - 1].to_string();
        }
    }
    name.to_string()
}

fn parse_schema(src: &str) -> Result<DeclaredSchema, String> {
    let tokens = tokenize(src)?;
    let mut statements = Vec::new();
    let mut start = 0;
    let mut in_trigger = false;
    for (index, token) in tokens.iter().enumerate() {
        if index == start {
            in_trigger = false;
        }
        if index == start + 1 || index == start + 2 {
            if token.is_word("TRIGGER") && tokens[start].is_word("CREATE") {
                in_trigger = true;
            }
        }
        if token.is_punct(';') {
            let ends_body = index > start && tokens[index - 1].is_word("END");
            if !in_trigger || ends_body {
                let group = &tokens[start..index];
                if !group.is_empty() {
                    let sql = src[group[0].start..token.end].to_string();
                    let object = classify(src, group)?;
                    statements.push(DeclaredStatement { sql, object });
                }
                start = index + 1;
            }
        }
    }
    if start < tokens.len() {
        return Err(format!(
            "line {}: statement without a terminating semicolon",
            tokens[start].line
        ));
    }
    Ok(DeclaredSchema { statements })
}

fn classify(src: &str, group: &[Token<'_>]) -> Result<DeclaredObject, String> {
    let line = group[0].line;
    let word = |i: usize, w: &str| group.get(i).is_some_and(|t| t.is_word(w));
    if word(0, "INSERT") {
        return Ok(DeclaredObject::Insert);
    }
    if !word(0, "CREATE") {
        return Err(format!("line {line}: unsupported statement `{}`", group[0].text));
    }
    let mut i = 1;
    let unique = word(i, "UNIQUE");
    if unique {
        i += 1;
    }
    let virtual_table = word(i, "VIRTUAL");
    if virtual_table {
        i += 1;
    }
    let kind = group
        .get(i)
        .ok_or_else(|| format!("line {line}: truncated CREATE"))?
        .text
        .to_ascii_uppercase();
    i += 1;
    if word(i, "IF") && word(i + 1, "NOT") && word(i + 2, "EXISTS") {
        i += 3;
    }
    let name = unquote(
        group
            .get(i)
            .ok_or_else(|| format!("line {line}: CREATE {kind} without a name"))?
            .text,
    );
    i += 1;
    match (kind.as_str(), virtual_table) {
        ("TABLE", true) => Ok(DeclaredObject::VirtualTable { name }),
        ("TABLE", false) => {
            let columns = parse_columns(src, &group[i..], line)?;
            Ok(DeclaredObject::Table { name, columns })
        }
        ("INDEX", false) => {
            if !word(i, "ON") {
                return Err(format!("line {line}: CREATE INDEX {name} without ON"));
            }
            let table = unquote(group.get(i + 1).ok_or_else(|| format!("line {line}: index {name} without a table"))?.text);
            Ok(DeclaredObject::Index { name, table })
        }
        ("TRIGGER", false) => {
            let on = group[i..]
                .iter()
                .position(|t| t.is_word("ON"))
                .ok_or_else(|| format!("line {line}: CREATE TRIGGER {name} without ON"))?;
            let table = unquote(
                group
                    .get(i + on + 1)
                    .ok_or_else(|| format!("line {line}: trigger {name} without a table"))?
                    .text,
            );
            Ok(DeclaredObject::Trigger { name, table })
        }
        _ => Err(format!("line {line}: unsupported CREATE {kind}")),
    }
}

/// `( column-def | table-constraint, … )` after the table name.
fn parse_columns(src: &str, rest: &[Token<'_>], line: usize) -> Result<Vec<DeclaredColumn>, String> {
    if !rest.first().is_some_and(|t| t.is_punct('(')) {
        return Err(format!("line {line}: CREATE TABLE without a column list"));
    }
    let mut depth = 0usize;
    let mut groups: Vec<&[Token<'_>]> = Vec::new();
    let mut item_start = 1;
    let mut closed = None;
    for (index, token) in rest.iter().enumerate() {
        if token.is_punct('(') {
            depth += 1;
        } else if token.is_punct(')') {
            depth -= 1;
            if depth == 0 {
                groups.push(&rest[item_start..index]);
                closed = Some(index);
                break;
            }
        } else if token.is_punct(',') && depth == 1 {
            groups.push(&rest[item_start..index]);
            item_start = index + 1;
        }
    }
    let closed = closed.ok_or_else(|| format!("line {line}: unbalanced parentheses in CREATE TABLE"))?;
    if rest.len() > closed + 1 {
        return Err(format!(
            "line {}: unsupported table option after the column list",
            rest[closed + 1].line
        ));
    }
    let mut columns = Vec::new();
    for group in groups {
        let Some(first) = group.first() else {
            return Err(format!("line {line}: empty column definition"));
        };
        if first.kind != Kind::Word {
            return Err(format!("line {}: expected a column name, found `{}`", first.line, first.text));
        }
        if ["CONSTRAINT", "PRIMARY", "UNIQUE", "CHECK", "FOREIGN"]
            .iter()
            .any(|k| first.is_word(k))
        {
            continue;
        }
        columns.push(DeclaredColumn {
            name: unquote(first.text),
            definition: render(src, group),
            unaddable: unaddable_reason(&group[1..]),
        });
    }
    Ok(columns)
}

/// The rules of `ALTER TABLE … ADD COLUMN` as SQLite enforces them.
fn unaddable_reason(constraints: &[Token<'_>]) -> Option<&'static str> {
    let mut not_null = false;
    let mut has_default = false;
    let mut null_default = false;
    let mut references = false;
    for (index, token) in constraints.iter().enumerate() {
        if token.kind != Kind::Word {
            continue;
        }
        let next = constraints.get(index + 1);
        if token.is_word("PRIMARY") {
            return Some("PRIMARY KEY");
        }
        if token.is_word("UNIQUE") {
            return Some("UNIQUE");
        }
        if token.is_word("GENERATED") || (token.is_word("AS") && next.is_some_and(|t| t.is_punct('('))) {
            return Some("generated column");
        }
        if token.is_word("NOT") && next.is_some_and(|t| t.is_word("NULL")) {
            not_null = true;
        }
        if token.is_word("REFERENCES") {
            references = true;
        }
        if token.is_word("DEFAULT") {
            has_default = true;
            match next {
                Some(t) if t.is_punct('(') => return Some("parenthesised DEFAULT expression"),
                Some(t) if t.is_word("CURRENT_TIME") || t.is_word("CURRENT_DATE") || t.is_word("CURRENT_TIMESTAMP") => {
                    return Some("DEFAULT CURRENT_*")
                }
                Some(t) if t.is_word("NULL") => null_default = true,
                _ => {}
            }
        }
    }
    if not_null && !has_default {
        return Some("NOT NULL without a DEFAULT");
    }
    if references && has_default && !null_default {
        return Some("REFERENCES with a non-NULL DEFAULT");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn declared() -> &'static DeclaredSchema {
        declared_schema().expect("SCHEMA_SQL parses")
    }

    #[test]
    fn schema_sql_parses_and_classifies_every_statement() {
        let schema = declared();
        let tables = schema.tables().count();
        let indexes = schema.statements.iter().filter(|s| matches!(s.object, DeclaredObject::Index { .. })).count();
        let triggers = schema.statements.iter().filter(|s| matches!(s.object, DeclaredObject::Trigger { .. })).count();
        let virtual_tables = schema.statements.iter().filter(|s| matches!(s.object, DeclaredObject::VirtualTable { .. })).count();
        let inserts = schema.statements.iter().filter(|s| matches!(s.object, DeclaredObject::Insert)).count();
        assert_eq!(virtual_tables, 1, "tu_fts");
        assert_eq!(inserts, 1, "schema_version seed");
        assert_eq!(triggers, 9, "three tu_fts triggers and six presence triggers");
        assert!(tables >= 30, "{tables}");
        assert!(indexes >= 40, "{indexes}");
        assert_eq!(schema.statements.len(), tables + indexes + triggers + virtual_tables + inserts);
        // Every statement is reproduced verbatim: replaying them is SCHEMA_SQL.
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        for statement in &schema.statements {
            conn.execute_batch(&statement.sql).unwrap();
        }
        let via_statements: Vec<String> = conn
            .prepare("SELECT name FROM sqlite_master WHERE sql IS NOT NULL ORDER BY name")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let batch = rusqlite::Connection::open_in_memory().unwrap();
        batch.execute_batch(SCHEMA_SQL).unwrap();
        let via_batch: Vec<String> = batch
            .prepare("SELECT name FROM sqlite_master WHERE sql IS NOT NULL ORDER BY name")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(via_statements, via_batch);
    }

    #[test]
    fn declared_columns_match_what_sqlite_reports_for_a_fresh_table() {
        let schema = declared();
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(SCHEMA_SQL).unwrap();
        for (table, columns, _) in schema.tables() {
            let live: Vec<String> = conn
                .prepare(&format!("PRAGMA table_info(\"{table}\")"))
                .unwrap()
                .query_map([], |r| r.get::<_, String>(1))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap();
            let declared: Vec<String> = columns.iter().map(|c| c.name.clone()).collect();
            assert_eq!(declared, live, "{table}");
        }
    }

    #[test]
    fn every_addable_definition_can_actually_be_added_and_matches_the_fresh_column() {
        let schema = declared();
        let fresh = rusqlite::Connection::open_in_memory().unwrap();
        fresh.execute_batch(SCHEMA_SQL).unwrap();
        let scratch = rusqlite::Connection::open_in_memory().unwrap();
        scratch.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        let shape = |conn: &rusqlite::Connection, table: &str, column: &str| -> (String, i32, Option<String>, i32) {
            conn.query_row(
                "SELECT type, \"notnull\", dflt_value, pk FROM pragma_table_info(?1) WHERE name = ?2",
                [table, column],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap()
        };
        let mut addable = 0;
        for (table, columns, _) in schema.tables() {
            scratch
                .execute_batch(&format!("CREATE TABLE \"{table}\"(\"{}\" TEXT)", columns[0].name))
                .unwrap();
            for column in &columns[1..] {
                if !column.is_addable() {
                    continue;
                }
                scratch
                    .execute_batch(&format!("ALTER TABLE \"{table}\" ADD COLUMN {}", column.definition))
                    .unwrap_or_else(|e| panic!("{table}.{}: {e}", column.name));
                assert_eq!(shape(&scratch, table, &column.name), shape(&fresh, table, &column.name), "{table}.{}", column.name);
                addable += 1;
            }
        }
        assert!(addable > 50, "{addable}");
    }

    #[test]
    fn unaddable_classification_names_the_reason() {
        let schema = declared();
        let reason = |t: &str, c: &str| schema.column(t, c).unwrap().unaddable;
        assert_eq!(reason("segments", "id"), Some("PRIMARY KEY"));
        assert_eq!(reason("characters", "key"), Some("UNIQUE"));
        assert_eq!(reason("segments", "file_id"), Some("NOT NULL without a DEFAULT"));
        assert_eq!(reason("segments", "created_at"), Some("parenthesised DEFAULT expression"));
        assert_eq!(reason("segments", "staged"), None);
        assert_eq!(reason("segments", "speaker_id"), None);
        assert_eq!(reason("segments", "target_present"), None);
        assert_eq!(reason("segments", "edit_revision"), None);
        assert_eq!(reason("project_files", "metadata"), None);
        assert_eq!(reason("restore_journal", "publish_state"), None);
        assert_eq!(
            schema.column("segments", "target_present").unwrap().definition,
            "target_present INTEGER NOT NULL DEFAULT 0 CHECK (target_present IN (0, 1))"
        );
        assert_eq!(
            schema.column("translation_units", "metadata").unwrap().definition,
            "metadata TEXT"
        );
    }

    #[test]
    fn tokenizer_handles_comments_quotes_and_trigger_bodies() {
        let parsed = parse_schema(
            "-- leading\nCREATE TABLE t (a TEXT /* c */ NOT NULL DEFAULT 'x;y', -- trailing\n b INTEGER DEFAULT (1+1), PRIMARY KEY (a));\n\
             CREATE TRIGGER IF NOT EXISTS tr AFTER INSERT ON t BEGIN INSERT INTO t(a) VALUES ('q'); SELECT 1; END;\n\
             CREATE UNIQUE INDEX IF NOT EXISTS i ON t(a) WHERE b > 0;",
        )
        .unwrap();
        assert_eq!(parsed.statements.len(), 3);
        let DeclaredObject::Table { columns, .. } = &parsed.statements[0].object else { panic!() };
        assert_eq!(columns[0].definition, "a TEXT NOT NULL DEFAULT 'x;y'");
        assert_eq!(columns[1].unaddable, Some("parenthesised DEFAULT expression"));
        assert!(matches!(&parsed.statements[1].object, DeclaredObject::Trigger { name, table } if name == "tr" && table == "t"));
        assert!(matches!(&parsed.statements[2].object, DeclaredObject::Index { name, table } if name == "i" && table == "t"));
        assert!(parse_schema("CREATE VIEW v AS SELECT 1;").is_err());
        assert!(parse_schema("CREATE TABLE t (a TEXT) WITHOUT ROWID;").is_err());
        assert!(parse_schema("CREATE TABLE t (a TEXT)").is_err());
    }
}
