//! Database schema definitions

/// SQL to create all tables
pub const SCHEMA_SQL: &str = r#"
-- ============================================================
-- Translation Memories
-- ============================================================

CREATE TABLE IF NOT EXISTS translation_memories (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT,
    tm_type TEXT NOT NULL CHECK (tm_type IN ('master', 'project', 'reference')),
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
    FOREIGN KEY (file_id) REFERENCES project_files(id) ON DELETE CASCADE,
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_seg_file ON segments(file_id);
CREATE INDEX IF NOT EXISTS idx_seg_project ON segments(project_id);
CREATE INDEX IF NOT EXISTS idx_seg_status ON segments(status);
CREATE INDEX IF NOT EXISTS idx_seg_file_idx ON segments(file_id, idx);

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
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_cards_project ON character_cards(project_id);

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

-- Speaker tag in the source text -> card. Speakers with no card are simply absent.
CREATE TABLE IF NOT EXISTS speaker_card_links (
    project_id TEXT NOT NULL,
    speaker TEXT NOT NULL,
    card_id TEXT NOT NULL,
    PRIMARY KEY (project_id, speaker),
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    FOREIGN KEY (card_id) REFERENCES character_cards(id) ON DELETE CASCADE
);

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

-- ============================================================
-- Schema Version
-- ============================================================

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
-- Voice model (v6). Also created by migration 6 for existing
-- databases; indexes over the columns added to segments and
-- translation_units live only there.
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
-- Versioned translation prompts (v7). Also created by migration 7
-- for existing databases.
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
-- Segment revisions and the operation log (v8). Also created by
-- migration 8 for existing databases; segments.edit_revision is
-- added there, and declared on the segments table above.
-- ============================================================

CREATE TABLE IF NOT EXISTS segment_revisions (
    id TEXT PRIMARY KEY,
    segment_id TEXT NOT NULL,
    version INTEGER NOT NULL,
    target_text TEXT NOT NULL,
    source_type TEXT NOT NULL CHECK (source_type IN ('human', 'mt', 'refinement', 'import')),
    character_card_id TEXT,
    prompt_id TEXT,
    notes TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    created_by TEXT,
    operation_id TEXT,
    edit_revision INTEGER,
    FOREIGN KEY (segment_id) REFERENCES segments(id) ON DELETE CASCADE,
    FOREIGN KEY (character_card_id) REFERENCES character_cards(id) ON DELETE SET NULL,
    FOREIGN KEY (prompt_id) REFERENCES translation_prompts(id) ON DELETE SET NULL
);

-- The segment_revisions indexes live only in migration 8. This batch is
-- replayed against existing databases before migrations run, and one of those
-- may carry a same-named table from an abandoned lineage whose columns these
-- indexes do not describe.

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
    PRIMARY KEY (client_id, segment_id)
);

CREATE INDEX IF NOT EXISTS idx_edit_drafts_project ON edit_drafts(project_id);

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
-- ============================================================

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
"#;

/// Current schema version
pub const SCHEMA_VERSION: i32 = 9;
