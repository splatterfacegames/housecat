//! Database schema definitions

/// Bootstrap SQL replayed before versioned migrations.
///
/// Callers that construct [`super::Database`] directly must call
/// [`super::run_migrations`] before using current-version features. Production
/// startup does this in `crate::init::init_database`; repository-only tests may
/// intentionally use this bootstrap schema alone.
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
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    modified_at TEXT NOT NULL DEFAULT (datetime('now')),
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
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    modified_at TEXT NOT NULL DEFAULT (datetime('now')),
    last_used_at TEXT,
    usage_count INTEGER NOT NULL DEFAULT 0,
    created_by TEXT,
    origin TEXT,
    quality INTEGER CHECK (quality IS NULL OR (quality >= 1 AND quality <= 5)),
    metadata TEXT, -- JSON
    -- Voice scope (schema v5). Portable text keys, deliberately NOT foreign
    -- keys: TUs outlive any one project's character rows, and ON DELETE SET
    -- NULL would silently turn a scoped TU into an unscoped one.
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
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    modified_at TEXT NOT NULL DEFAULT (datetime('now')),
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
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    modified_at TEXT NOT NULL DEFAULT (datetime('now')),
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
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    modified_at TEXT NOT NULL DEFAULT (datetime('now')),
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
    imported_at TEXT NOT NULL DEFAULT (datetime('now')),
    modified_at TEXT NOT NULL DEFAULT (datetime('now')),
    stats TEXT NOT NULL DEFAULT '{}', -- JSON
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
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    modified_at TEXT NOT NULL DEFAULT (datetime('now')),
    modified_by TEXT,
    -- Speaker attribution and narrative phase (schema v5).
    -- speaker_raw is the tag exactly as the parser found it; resolution to a
    -- character happens later and may never happen at all.
    -- No CHECK on the *_source columns: ADD COLUMN can carry a CHECK but does
    -- not validate it against existing rows, which would make a migrated
    -- schema subtly different from a fresh one. Enforced in Rust instead.
    speaker_raw TEXT,
    speaker_id TEXT REFERENCES characters(id) ON DELETE SET NULL,
    speaker_source TEXT,               -- 'parser' | 'alias' | 'manual'
    phase_id TEXT REFERENCES character_phases(id) ON DELETE SET NULL,
    phase_source TEXT,                 -- 'boundary' | 'default' | 'manual'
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
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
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
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    modified_at TEXT NOT NULL DEFAULT (datetime('now'))
);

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
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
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
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- ============================================================
-- Segment Revisions (LLM translation history)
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
    FOREIGN KEY (segment_id) REFERENCES segments(id) ON DELETE CASCADE,
    FOREIGN KEY (character_card_id) REFERENCES character_cards(id) ON DELETE SET NULL,
    FOREIGN KEY (prompt_id) REFERENCES translation_prompts(id) ON DELETE SET NULL
);

CREATE INDEX IF NOT EXISTS idx_sr_segment ON segment_revisions(segment_id);
CREATE INDEX IF NOT EXISTS idx_sr_segment_version ON segment_revisions(segment_id, version);
CREATE INDEX IF NOT EXISTS idx_sr_character_card ON segment_revisions(character_card_id);
CREATE INDEX IF NOT EXISTS idx_sr_prompt ON segment_revisions(prompt_id);
CREATE INDEX IF NOT EXISTS idx_sr_source_type ON segment_revisions(source_type);

-- ============================================================
-- Character Card Groups
-- ============================================================

CREATE TABLE IF NOT EXISTS character_card_groups (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- ============================================================
-- Character Cards (Voice Profiles for LLM)
-- ============================================================

CREATE TABLE IF NOT EXISTS character_cards (
    id TEXT PRIMARY KEY,
    group_id TEXT,
    name TEXT NOT NULL,
    voice_profile TEXT NOT NULL, -- JSON: formality, speech patterns
    vocabulary_notes TEXT,
    example_segment_ids TEXT NOT NULL DEFAULT '[]', -- JSON array of segment IDs
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now')),
    FOREIGN KEY (group_id) REFERENCES character_card_groups(id) ON DELETE SET NULL
);

CREATE INDEX IF NOT EXISTS idx_cc_group ON character_cards(group_id);
CREATE INDEX IF NOT EXISTS idx_cc_name ON character_cards(name);

-- ============================================================
-- Project-Character Card Links
-- ============================================================

CREATE TABLE IF NOT EXISTS project_character_cards (
    project_id TEXT NOT NULL,
    character_card_id TEXT NOT NULL,
    PRIMARY KEY (project_id, character_card_id),
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    FOREIGN KEY (character_card_id) REFERENCES character_cards(id) ON DELETE CASCADE
);

-- ============================================================
-- Translation Prompts (Versioned LLM prompts)
-- ============================================================

CREATE TABLE IF NOT EXISTS translation_prompts (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    version INTEGER NOT NULL DEFAULT 1,
    model_target TEXT, -- optional: target model/provider (e.g., "gpt-4", "ollama:llama3")
    system_prompt TEXT NOT NULL,
    user_template TEXT NOT NULL, -- with placeholders: {source}, {target}, {character}, {context_before}, {context_after}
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
-- Characters (schema v5) -- voice model
--
-- Distinct from the older `character_cards` above, which stays exactly as it
-- is: `segment_revisions.character_card_id` has a foreign key onto it, and
-- changing a foreign key in SQLite means rebuilding the table.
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

-- ============================================================
-- Character Phases
-- ============================================================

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

-- ============================================================
-- Character Aliases (speaker tag -> character)
-- ============================================================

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

-- ============================================================
-- Project-Character Links
-- ============================================================

CREATE TABLE IF NOT EXISTS project_characters (
    project_id TEXT NOT NULL,
    character_id TEXT NOT NULL,
    default_phase_id TEXT,
    PRIMARY KEY (project_id, character_id),
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    FOREIGN KEY (character_id) REFERENCES characters(id) ON DELETE CASCADE,
    FOREIGN KEY (default_phase_id) REFERENCES character_phases(id) ON DELETE SET NULL
);

-- ============================================================
-- Character Phase Boundaries
--
-- The ONLY authoritative record of where a narrative phase begins.
-- Written exclusively by services::voice::mark_phase_boundary.
-- Never inferred, never derived from text. A boundary applies from from_idx
-- onward until the next boundary for the same character in the same file.
-- ============================================================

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

-- NOTE: the indexes over the v5 columns added to `segments` and
-- `translation_units` (idx_seg_speaker, idx_seg_phase, idx_seg_unattributed,
-- idx_tu_voice, idx_tu_hash_voice) deliberately live ONLY in migration 5, not
-- here. `Database::new` runs this whole batch against *existing* databases
-- before migrations run, and `CREATE INDEX IF NOT EXISTS ... ON segments(speaker_id)`
-- fails outright on a database whose `segments` table does not have that
-- column yet. Migration 5 creates them after the ADD COLUMNs, and migrations
-- always run on both fresh and upgraded databases, so both end up identical.

-- The schema-v6 operation tables, edit_revision columns, and revision indexes
-- likewise live only in migration 6. Database startup replays SCHEMA_SQL before
-- migrations. Creating any v6 object here would mutate a v5 database before
-- migration 6 can reject duplicate legacy revision versions and roll back.

-- ============================================================
-- Schema Version
-- ============================================================

CREATE TABLE IF NOT EXISTS schema_version (
    version INTEGER PRIMARY KEY,
    applied_at TEXT NOT NULL DEFAULT (datetime('now'))
);

INSERT OR IGNORE INTO schema_version (version) VALUES (1);
"#;

/// Current schema version
pub const SCHEMA_VERSION: i32 = 6;
