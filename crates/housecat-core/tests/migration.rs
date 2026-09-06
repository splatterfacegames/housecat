//! Migration safety harness (Milestone B, step B0).
//!
//! Three independent guarantees, each a separate test:
//!
//! 1. **Spike** — `ALTER TABLE ... ADD COLUMN ... REFERENCES` really works
//!    under `PRAGMA foreign_keys = ON` on the SQLite version bundled by the
//!    pinned rusqlite. The whole Milestone B schema design rests on this.
//! 2. **Row identity** — migrating a populated database leaves every
//!    pre-existing row byte-identical and every newly added column NULL.
//! 3. **Fresh-vs-migrated parity** — a database created from `SCHEMA_SQL` and
//!    a database migrated up from a historical version end up with the same
//!    `sqlite_master` SQL and the same `pragma_table_info` for every object.
//!
//! Everything runs against temporary databases. The real user database at
//! `%APPDATA%\housecat\HouseCat\data\housecat.db` is never opened.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use housecat_core::db::migrations::{self, get_version};
use housecat_core::db::schema::{SCHEMA_SQL, SCHEMA_VERSION};
use rusqlite::types::Value;
use rusqlite::Connection;
use tempfile::TempDir;

// ============================================================
// Frozen historical fixture
// ============================================================

/// `SCHEMA_SQL` exactly as it stood at schema version 2 (commit 288a369,
/// before the LLM-workflow tables landed in migration 3).
///
/// This is a golden fixture: it reproduces how databases in the field were
/// actually built, so migrating from it exercises migration 3 and 4 for real
/// rather than skipping over them because a modern `SCHEMA_SQL` already
/// created their tables. **Never update this to track `SCHEMA_SQL`** — the
/// point is that it does not move.
const LEGACY_V2_SCHEMA_SQL: &str = r#"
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
    FOREIGN KEY (tm_id) REFERENCES translation_memories(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_tu_tm ON translation_units(tm_id);
CREATE INDEX IF NOT EXISTS idx_tu_hash ON translation_units(source_hash);
CREATE INDEX IF NOT EXISTS idx_tu_context_hash ON translation_units(context_prev_hash);
CREATE INDEX IF NOT EXISTS idx_tu_langs ON translation_units(source_lang, target_lang);
CREATE INDEX IF NOT EXISTS idx_tu_source ON translation_units(source_normalized);

CREATE VIRTUAL TABLE IF NOT EXISTS tu_fts USING fts5(
    source,
    target,
    content='translation_units',
    content_rowid='rowid'
);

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
    FOREIGN KEY (file_id) REFERENCES project_files(id) ON DELETE CASCADE,
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_seg_file ON segments(file_id);
CREATE INDEX IF NOT EXISTS idx_seg_project ON segments(project_id);
CREATE INDEX IF NOT EXISTS idx_seg_status ON segments(status);
CREATE INDEX IF NOT EXISTS idx_seg_file_idx ON segments(file_id, idx);

CREATE TABLE IF NOT EXISTS clients (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    email TEXT,
    notes TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    rate_per_word REAL,
    currency TEXT
);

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

CREATE TABLE IF NOT EXISTS style_references (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT,
    project_ids TEXT, -- JSON array
    tm_ids TEXT, -- JSON array
    max_examples INTEGER NOT NULL DEFAULT 5,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS project_tm_links (
    project_id TEXT NOT NULL,
    tm_id TEXT NOT NULL,
    priority INTEGER NOT NULL DEFAULT 0,
    read_only INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (project_id, tm_id),
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    FOREIGN KEY (tm_id) REFERENCES translation_memories(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS project_glossary_links (
    project_id TEXT NOT NULL,
    glossary_id TEXT NOT NULL,
    priority INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (project_id, glossary_id),
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    FOREIGN KEY (glossary_id) REFERENCES glossaries(id) ON DELETE CASCADE
);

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

CREATE TABLE IF NOT EXISTS app_settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS schema_version (
    version INTEGER PRIMARY KEY,
    applied_at TEXT NOT NULL DEFAULT (datetime('now'))
);

INSERT OR IGNORE INTO schema_version (version) VALUES (1);
"#;

/// Schema objects known to differ between a fresh and a migrated database
/// *before* Milestone B, and deliberately left alone (see risk 2 in
/// MILESTONE-B-PLAN.md). The parity test fails on anything not listed here.
const KNOWN_DIVERGENCES: &[&str] = &["translation_prompts"];

// ============================================================
// Helpers
// ============================================================

fn open(dir: &Path, name: &str) -> Connection {
    let conn = Connection::open(dir.join(name)).expect("open temp db");
    conn.execute_batch("PRAGMA foreign_keys = ON;")
        .expect("enable foreign keys");
    conn
}

/// A database built the way a real one in the field was: created at schema
/// version 2, then upgraded through migrations 3 and 4.
fn build_legacy_v4(conn: &mut Connection) {
    conn.execute_batch(LEGACY_V2_SCHEMA_SQL)
        .expect("apply frozen v2 schema");
    migrations::migrate_to(conn, 4).expect("migrate legacy db to v4");
    assert_eq!(get_version(conn).unwrap(), 4, "fixture must sit at v4");
}

/// A populated-schema-compatible database pinned immediately before the B1
/// operation foundation. Building it through the frozen v2 fixture keeps the
/// test independent of current `SCHEMA_SQL`.
fn build_legacy_v5(conn: &mut Connection) {
    build_legacy_v4(conn);
    populate(conn);
    migrations::migrate_to(conn, 5).expect("migrate legacy db to v5");
    assert_eq!(get_version(conn).unwrap(), 5, "fixture must sit at v5");
}

/// A database created from the current `SCHEMA_SQL`, as `Database::new` does.
fn build_fresh(conn: &mut Connection) {
    conn.execute_batch(SCHEMA_SQL).expect("apply SCHEMA_SQL");
    migrations::migrate_to(conn, SCHEMA_VERSION).expect("migrate fresh db");
}

/// Collapse formatting so that DDL written with different indentation and
/// comments in `SCHEMA_SQL` versus a migration arm compares equal. Genuine
/// differences (a `CHECK`, a `DEFAULT`, a missing column) survive this.
///
/// For `CREATE TABLE` the top-level items inside the outermost parentheses are
/// also sorted, because `ALTER TABLE ... ADD COLUMN` appends the new column
/// after any table-level `FOREIGN KEY` clauses while `SCHEMA_SQL` naturally
/// writes columns before them. That is a difference in stored DDL *text* only;
/// column order itself is checked separately and exactly by
/// `pragma_table_info`.
fn normalize_sql(sql: &str) -> String {
    let mut out = String::new();
    for line in sql.lines() {
        // Strip `--` line comments. No string literal in this schema contains
        // a `--`, so a naive split is safe here.
        let code = match line.find("--") {
            Some(i) => &line[..i],
            None => line,
        };
        out.push(' ');
        out.push_str(code);
    }
    // Collapse all runs of whitespace, and drop whitespace around punctuation
    // so `foo (bar)` and `foo(bar)` compare equal.
    let collapsed: String = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let collapsed = collapsed
        .replace(" (", "(")
        .replace("( ", "(")
        .replace(" )", ")")
        .replace(" ,", ",")
        .trim()
        .to_string();

    canonicalize_table_body(&collapsed)
}

/// Sort the top-level, comma-separated items of a `CREATE TABLE` body.
/// Anything that is not a plain `CREATE TABLE` is returned unchanged
/// (`CREATE VIRTUAL TABLE ... USING fts5(...)` included).
fn canonicalize_table_body(sql: &str) -> String {
    let Some(open) = sql.find('(') else {
        return sql.to_string();
    };
    if !sql[..open].to_ascii_uppercase().contains("CREATE TABLE") {
        return sql.to_string();
    }
    let Some(close) = sql.rfind(')') else {
        return sql.to_string();
    };
    if close < open {
        return sql.to_string();
    }

    let body = &sql[open + 1..close];
    let mut items: Vec<String> = Vec::new();
    let mut depth = 0usize;
    let mut in_str = false;
    let mut current = String::new();
    for ch in body.chars() {
        match ch {
            '\'' => {
                in_str = !in_str;
                current.push(ch);
            }
            '(' if !in_str => {
                depth += 1;
                current.push(ch);
            }
            ')' if !in_str => {
                depth = depth.saturating_sub(1);
                current.push(ch);
            }
            ',' if !in_str && depth == 0 => {
                items.push(current.trim().to_string());
                current = String::new();
            }
            _ => current.push(ch),
        }
    }
    if !current.trim().is_empty() {
        items.push(current.trim().to_string());
    }
    items.sort();

    format!("{}({}){}", &sql[..open], items.join(", "), &sql[close + 1..])
}

/// name -> normalized DDL, for every non-internal object in `sqlite_master`.
fn schema_objects(conn: &Connection) -> BTreeMap<String, String> {
    let mut stmt = conn
        .prepare(
            "SELECT name, type, sql FROM sqlite_master
             WHERE sql IS NOT NULL AND name NOT LIKE 'sqlite_%'
             ORDER BY name",
        )
        .unwrap();
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })
        .unwrap();

    let mut map = BTreeMap::new();
    for row in rows {
        let (name, kind, sql) = row.unwrap();
        map.insert(format!("{}:{}", kind, name), normalize_sql(&sql));
    }
    map
}

/// `(cid, name, type, notnull, dflt_value, pk)` for one table.
type ColumnInfo = (i64, String, String, i64, Option<String>, i64);

fn table_info(conn: &Connection, table: &str) -> Vec<ColumnInfo> {
    let mut stmt = conn
        .prepare("SELECT cid, name, type, \"notnull\", dflt_value, pk FROM pragma_table_info(?1)")
        .unwrap();
    stmt.query_map([table], |r| {
        Ok((
            r.get(0)?,
            r.get(1)?,
            r.get(2)?,
            r.get(3)?,
            r.get(4)?,
            r.get(5)?,
        ))
    })
    .unwrap()
    .map(|r| r.unwrap())
    .collect()
}

fn column_names(conn: &Connection, table: &str) -> Vec<String> {
    table_info(conn, table).into_iter().map(|c| c.1).collect()
}

/// Every ordinary table worth snapshotting: no SQLite internals, no FTS5
/// shadow tables (they have no stable rowid ordering of their own and are
/// covered by the FTS integrity check instead).
fn user_tables(conn: &Connection) -> Vec<String> {
    let mut stmt = conn
        .prepare(
            "SELECT name FROM sqlite_master
             WHERE type = 'table'
               AND name NOT LIKE 'sqlite_%'
               AND name NOT LIKE 'tu_fts%'
             ORDER BY name",
        )
        .unwrap();
    stmt.query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .map(|r| r.unwrap())
        .collect()
}

/// All rows of `table`, restricted to `columns`, ordered by rowid.
/// `ADD COLUMN` never renumbers rowids, so this ordering is stable across
/// the migration.
fn dump(conn: &Connection, table: &str, columns: &[String]) -> Vec<Vec<Value>> {
    let cols = columns
        .iter()
        .map(|c| format!("\"{}\"", c))
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!("SELECT {} FROM \"{}\" ORDER BY rowid", cols, table);
    let mut stmt = conn.prepare(&sql).unwrap();
    let n = columns.len();
    stmt.query_map([], |r| {
        let mut row = Vec::with_capacity(n);
        for i in 0..n {
            row.push(r.get::<_, Value>(i)?);
        }
        Ok(row)
    })
    .unwrap()
    .map(|r| r.unwrap())
    .collect()
}

/// Every pre-existing row must come back byte-identical. `schema_version` is
/// the one table a migration is *supposed* to write to, and it may only ever
/// gain rows: the existing ones must still be there, unchanged, in order.
fn assert_rows_preserved(table: &str, old_rows: &[Vec<Value>], new_rows: &[Vec<Value>]) {
    if table == "schema_version" {
        assert!(
            new_rows.len() >= old_rows.len() && new_rows.starts_with(old_rows),
            "schema_version: existing rows were rewritten\n  before: {:?}\n  after:  {:?}",
            old_rows,
            new_rows
        );
        return;
    }
    assert_eq!(
        new_rows, old_rows,
        "{}: pre-existing row data changed during migration",
        table
    );
}

/// Representative rows across every table a v4 database can hold, including
/// the FK-linked ones, so the migration has real data to preserve.
fn populate(conn: &Connection) {
    conn.execute_batch(
        r#"
        INSERT INTO clients (id, name, email, notes, created_at, rate_per_word, currency)
        VALUES ('client-1', 'Acme Games', 'loc@acme.example', 'NDA on file', '2024-01-02 03:04:05', 0.085, 'JPY');

        INSERT INTO projects (id, name, source_lang, target_lang, created_at, modified_at, path, settings, stats, client_id)
        VALUES ('proj-1', 'Tokimeki 4', 'ja', 'en', '2024-01-02 03:04:06', '2024-05-06 07:08:09',
                'B:\projects\tokimeki4', '{"fuzzy_threshold":75}', '{"segments":3}', 'client-1');
        INSERT INTO projects (id, name, source_lang, target_lang, created_at, modified_at, path, settings, stats, client_id)
        VALUES ('proj-2', 'No client', 'ja', 'en', '2024-02-02 03:04:06', '2024-05-06 07:08:09',
                '/tmp/p2', '{}', '{}', NULL);

        INSERT INTO project_files (id, project_id, filename, format, relative_path, imported_at, modified_at, stats)
        VALUES ('file-1', 'proj-1', 'ch01.vtt', 'vtt', 'src/ch01.vtt', '2024-01-03 00:00:00', '2024-01-03 00:00:00', '{"count":3}');

        INSERT INTO segments (id, file_id, project_id, idx, source, target, status, locked, staged, match_info, notes, metadata, created_at, modified_at, modified_by)
        VALUES ('seg-1', 'file-1', 'proj-1', 0, 'SRC-A', 'Hello', 'translated', 0, 0, '{"score":100}', '[]', '{"original_id":"1"}', '2024-01-03 00:00:01', '2024-01-04 00:00:01', 'jetha');
        INSERT INTO segments (id, file_id, project_id, idx, source, target, status, locked, staged, match_info, notes, metadata, created_at, modified_at, modified_by)
        VALUES ('seg-2', 'file-1', 'proj-1', 1, 'SRC-B', '', 'draft', 0, 0, NULL, NULL, NULL, '2024-01-03 00:00:02', '2024-01-03 00:00:02', NULL);
        INSERT INTO segments (id, file_id, project_id, idx, source, target, status, locked, staged, match_info, notes, metadata, created_at, modified_at, modified_by)
        VALUES ('seg-3', 'file-1', 'proj-1', 2, 'Line with "quotes" and ''apostrophes''', 'ok', 'approved', 1, 1, '{}', '["note"]', '{}', '2024-01-03 00:00:03', '2024-01-03 00:00:03', 'jetha');

        INSERT INTO translation_memories (id, name, description, tm_type, source_lang, target_lang, created_at, modified_at, entry_count, client_id)
        VALUES ('tm-master', 'Master', 'Career corpus', 'master', 'ja', 'en', '2023-01-01 00:00:00', '2024-01-01 00:00:00', 2, NULL);
        INSERT INTO translation_memories (id, name, description, tm_type, source_lang, target_lang, created_at, modified_at, entry_count, client_id)
        VALUES ('tm-client', 'Acme TM', NULL, 'reference', 'ja', 'en', '2023-01-01 00:00:00', '2024-01-01 00:00:00', 1, 'client-1');

        INSERT INTO translation_units (id, tm_id, source_lang, target_lang, source, target, source_normalized, source_hash, context_prev, context_next, context_prev_hash, created_at, modified_at, last_used_at, usage_count, created_by, origin, quality, metadata)
        VALUES ('tu-1', 'tm-master', 'ja', 'en', 'SRC-A', 'Hello', 'SRC-A', 123456789, 'prev', 'next', 987654321, '2023-01-01 00:00:00', '2023-01-01 00:00:00', '2024-01-01 00:00:00', 7, 'jetha', 'manual', 5, '{"k":"v"}');
        INSERT INTO translation_units (id, tm_id, source_lang, target_lang, source, target, source_normalized, source_hash, context_prev, context_next, context_prev_hash, created_at, modified_at, last_used_at, usage_count, created_by, origin, quality, metadata)
        VALUES ('tu-2', 'tm-master', 'ja', 'en', 'SRC-B', 'I wonder...', 'SRC-B...', -223456789, NULL, NULL, NULL, '2023-01-01 00:00:00', '2023-01-01 00:00:00', NULL, 0, NULL, NULL, NULL, NULL);
        INSERT INTO translation_units (id, tm_id, source_lang, target_lang, source, target, source_normalized, source_hash, context_prev, context_next, context_prev_hash, created_at, modified_at, last_used_at, usage_count, created_by, origin, quality, metadata)
        VALUES ('tu-3', 'tm-client', 'ja', 'en', 'SRC-C', 'Confirm', 'SRC-C', 42, NULL, NULL, NULL, '2023-01-01 00:00:00', '2023-01-01 00:00:00', NULL, 1, NULL, 'import', 3, NULL);

        INSERT INTO glossaries (id, name, description, source_lang, target_lang, created_at, modified_at, entry_count, subject, client_id)
        VALUES ('gl-1', 'Acme terms', NULL, 'ja', 'en', '2023-01-01 00:00:00', '2023-01-01 00:00:00', 1, 'games', 'client-1');

        INSERT INTO glossary_entries (id, glossary_id, source_term, target_term, pos, status, source_definition, target_definition, source_example, target_example, forbidden_terms, source_synonyms, target_synonyms, subject, notes, case_sensitive, exact_match, created_at, modified_at)
        VALUES ('ge-1', 'gl-1', 'TERM-A', 'special move', 'noun', 'approved', NULL, NULL, NULL, NULL, '["ultimate"]', '[]', '[]', 'games', NULL, 0, 1, '2023-01-01 00:00:00', '2023-01-01 00:00:00');

        INSERT INTO project_tm_links (project_id, tm_id, priority, read_only) VALUES ('proj-1', 'tm-master', 10, 1);
        INSERT INTO project_glossary_links (project_id, glossary_id, priority) VALUES ('proj-1', 'gl-1', 0);

        INSERT INTO voice_profiles (id, name, description, tone_keywords, formality, audience, style_guidelines, examples, preferred_terms, avoided_terms, grammatical_person, voice_preference, created_at, modified_at)
        VALUES ('vp-1', 'Casual', NULL, '["warm"]', 2, 'teens', NULL, '[]', '[]', '[]', 'second', 'active', '2023-01-01 00:00:00', '2023-01-01 00:00:00');

        INSERT INTO style_references (id, name, description, project_ids, tm_ids, max_examples, created_at)
        VALUES ('sr-1', 'Ref', NULL, '["proj-1"]', '["tm-master"]', 5, '2023-01-01 00:00:00');

        INSERT INTO mt_configs (id, provider, api_key_encrypted, endpoint, model, enabled, priority, rate_limit, settings)
        VALUES ('mt-1', 'deepl', NULL, NULL, NULL, 1, 0, NULL, '{}');

        INSERT INTO app_settings (key, value, updated_at) VALUES ('theme', 'dark', '2024-01-01 00:00:00');

        -- Tables introduced by migration 3
        INSERT INTO character_card_groups (id, name, description, created_at, updated_at)
        VALUES ('ccg-1', 'Main cast', NULL, '2024-01-01 00:00:00', '2024-01-01 00:00:00');

        INSERT INTO character_cards (id, group_id, name, voice_profile, vocabulary_notes, example_segment_ids, created_at, updated_at)
        VALUES ('cc-1', 'ccg-1', 'Miyako', '{"formality":2}', 'uses kansai-ben', '["seg-1"]', '2024-01-01 00:00:00', '2024-01-01 00:00:00');

        INSERT INTO project_character_cards (project_id, character_card_id) VALUES ('proj-1', 'cc-1');

        INSERT INTO translation_prompts (id, name, version, model_target, system_prompt, user_template, character_card_ids, parent_id, created_at, updated_at)
        VALUES ('tp-1', 'Base', 1, 'any', 'You are a translator.', '{source}', '[]', NULL, '2024-01-01 00:00:00', '2024-01-01 00:00:00');

        INSERT INTO segment_revisions (id, segment_id, version, target_text, source_type, character_card_id, prompt_id, notes, created_at, created_by)
        VALUES ('sr-1', 'seg-1', 1, 'Hi there', 'mt', 'cc-1', 'tp-1', NULL, '2024-01-05 00:00:00', 'ollama');
        INSERT INTO segment_revisions (id, segment_id, version, target_text, source_type, character_card_id, prompt_id, notes, created_at, created_by)
        VALUES ('sr-2', 'seg-1', 2, 'Hello', 'human', NULL, NULL, 'polished', '2024-01-06 00:00:00', 'jetha');
        "#,
    )
    .expect("populate v4 fixture");

    // Awkward values, bound as parameters so the source file stays ASCII:
    // real CJK, an embedded newline, a lone surrogate-free astral char, and a
    // BLOB. If the migration rewrote any table these would be the first to
    // come back mangled.
    conn.execute(
        "INSERT INTO segments (id, file_id, project_id, idx, source, target, status, locked, staged, match_info, notes, metadata, created_at, modified_at, modified_by)
         VALUES ('seg-4', 'file-1', 'proj-1', 3, ?1, ?2, 'translated', 0, 0, NULL, NULL, ?3, '2024-01-03 00:00:04', '2024-01-03 00:00:04', NULL)",
        rusqlite::params![
            "\u{3053}\u{3093}\u{306b}\u{3061}\u{306f}\u{3001}\u{4e16}\u{754c}",
            "Hello,\nworld \u{1f431}",
            "{\"tab\":\"\t\",\"quote\":\"\\\"\"}",
        ],
    )
    .expect("insert unicode fixture row");

    conn.execute(
        "INSERT INTO app_settings (key, value, updated_at) VALUES ('blobbish', ?1, '2024-01-01 00:00:00')",
        rusqlite::params![vec![0u8, 1, 2, 255, 0]],
    )
    .expect("insert blob fixture row");
}

// ============================================================
// 1. Spike: ADD COLUMN ... REFERENCES under FK enforcement
// ============================================================

/// SQLite permits `ALTER TABLE ... ADD COLUMN ... REFERENCES ...` while
/// `foreign_keys` is ON only when the new column's default is NULL. Every
/// column Milestone B adds omits DEFAULT, so this must hold. If this test
/// ever fails, the schema design must change before the migration is written.
#[test]
fn spike_add_column_with_references_under_fk_enforcement() {
    eprintln!("bundled SQLite version: {}", rusqlite::version());

    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();

    let fk_on: i64 = conn
        .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
        .unwrap();
    assert_eq!(fk_on, 1, "the spike is meaningless without FK enforcement");

    conn.execute_batch(
        r#"
        CREATE TABLE parent (id TEXT PRIMARY KEY);
        CREATE TABLE child (id TEXT PRIMARY KEY, name TEXT);
        INSERT INTO parent (id) VALUES ('p1');
        INSERT INTO child (id, name) VALUES ('c1', 'pre-existing row');
        "#,
    )
    .unwrap();

    // The operation under test, in exactly the form migration 5 uses.
    conn.execute_batch(
        "ALTER TABLE child ADD COLUMN parent_id TEXT REFERENCES parent(id) ON DELETE SET NULL;",
    )
    .expect("ADD COLUMN ... REFERENCES must succeed under PRAGMA foreign_keys = ON");

    // The pre-existing row picks up NULL, which no FK can reject.
    let v: Value = conn
        .query_row("SELECT parent_id FROM child WHERE id = 'c1'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(v, Value::Null, "existing rows must get NULL");

    // The constraint is live, not decorative.
    let bad = conn.execute("UPDATE child SET parent_id = 'ghost' WHERE id = 'c1'", []);
    assert!(
        bad.is_err(),
        "the new FK must actually be enforced after ADD COLUMN"
    );

    conn.execute("UPDATE child SET parent_id = 'p1' WHERE id = 'c1'", [])
        .unwrap();

    // ON DELETE SET NULL fires for a column added by ALTER TABLE.
    conn.execute("DELETE FROM parent WHERE id = 'p1'", []).unwrap();
    let v: Value = conn
        .query_row("SELECT parent_id FROM child WHERE id = 'c1'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(v, Value::Null, "ON DELETE SET NULL must fire");

    // And nothing is left dangling.
    let mut stmt = conn.prepare("PRAGMA foreign_key_check").unwrap();
    let violations = stmt.query_map([], |_| Ok(())).unwrap().count();
    assert_eq!(violations, 0, "foreign_key_check must be clean");
}

// ============================================================
// 2. Row identity across the migration
// ============================================================

#[test]
fn migration_preserves_every_existing_row_byte_for_byte() {
    let dir = TempDir::new().unwrap();
    let mut conn = open(dir.path(), "legacy.db");
    build_legacy_v4(&mut conn);
    populate(&conn);

    // Snapshot the v4 shape and contents.
    let tables = user_tables(&conn);
    assert!(
        tables.contains(&"segments".to_string())
            && tables.contains(&"translation_units".to_string()),
        "fixture must contain the tables the migration touches"
    );

    let before: BTreeMap<String, (Vec<String>, Vec<Vec<Value>>)> = tables
        .iter()
        .map(|t| {
            let cols = column_names(&conn, t);
            let rows = dump(&conn, t, &cols);
            (t.clone(), (cols, rows))
        })
        .collect();

    let total_rows: usize = before.values().map(|(_, r)| r.len()).sum();
    assert!(total_rows > 20, "fixture is too thin to prove anything");

    migrations::migrate(&mut conn).expect("v4 -> current migration must succeed");
    assert_eq!(get_version(&conn).unwrap(), SCHEMA_VERSION);

    // Every pre-existing table still exists, with its old columns in their
    // old positions holding their old values.
    for (table, (old_cols, old_rows)) in &before {
        let new_cols = column_names(&conn, table);
        assert!(
            new_cols.len() >= old_cols.len(),
            "{}: columns were removed by the migration",
            table
        );
        assert_eq!(
            &new_cols[..old_cols.len()],
            &old_cols[..],
            "{}: pre-existing columns must keep their names and order",
            table
        );

        let new_rows = dump(&conn, table, old_cols);
        assert_rows_preserved(table, old_rows, &new_rows);

        // Nullable provenance columns remain NULL on legacy rows. The B1 CAS
        // token is deliberately different: all legacy segments enter v6 at
        // revision zero.
        let added: Vec<String> = new_cols[old_cols.len()..].to_vec();
        if !added.is_empty() && !old_rows.is_empty() {
            for row in dump(&conn, table, &added) {
                for (col, val) in added.iter().zip(row.iter()) {
                    let expected = if table == "segments" && col == "edit_revision" {
                        Value::Integer(0)
                    } else {
                        Value::Null
                    };
                    assert_eq!(val, &expected, "{}.{} has the wrong legacy value", table, col);
                }
            }
        }
    }

    // No FK the migration introduced is violated by existing data...
    let mut stmt = conn.prepare("PRAGMA foreign_key_check").unwrap();
    let violations: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    assert!(
        violations.is_empty(),
        "foreign_key_check found violations after migration: {:?}",
        violations
    );

    // ...and the FTS index is still coherent.
    conn.execute_batch("INSERT INTO tu_fts(tu_fts) VALUES('integrity-check');")
        .expect("tu_fts integrity check must pass after migration");

    let hits: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM tu_fts WHERE tu_fts MATCH 'Hello'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(hits, 1, "concordance search must still find pre-existing TUs");

    // Sanity: the migration is only ever additive on the hot tables.
    let mut stmt = conn.prepare("PRAGMA integrity_check").unwrap();
    let result: String = stmt.query_row([], |r| r.get(0)).unwrap();
    assert_eq!(result, "ok", "database integrity check failed");
}

/// A second `migrate` must be a no-op, and re-running the migration arm
/// directly must not fail on already-created objects.
#[test]
fn migration_is_idempotent() {
    let dir = TempDir::new().unwrap();
    let mut conn = open(dir.path(), "legacy.db");
    build_legacy_v4(&mut conn);
    populate(&conn);

    migrations::migrate(&mut conn).unwrap();
    let after_first = schema_objects(&conn);

    migrations::migrate(&mut conn).unwrap();
    let after_second = schema_objects(&conn);

    assert_eq!(after_first, after_second, "re-migrating changed the schema");
    assert_eq!(get_version(&conn).unwrap(), SCHEMA_VERSION);
}

/// The real startup path is `Database::new` -> `execute_batch(SCHEMA_SQL)` ->
/// `run_migrations`, i.e. `SCHEMA_SQL` is replayed against *existing*
/// databases before migrations run. Any statement in `SCHEMA_SQL` that assumes
/// a column a migration has not added yet blows up there, so this reproduces
/// that exact order against a populated v4 database.
#[test]
fn real_startup_path_upgrades_a_populated_v4_database() {
    let dir = TempDir::new().unwrap();
    let mut conn = open(dir.path(), "housecat.db");
    build_legacy_v4(&mut conn);
    populate(&conn);

    let tables = user_tables(&conn);
    let before: BTreeMap<String, (Vec<String>, Vec<Vec<Value>>)> = tables
        .iter()
        .map(|t| {
            let cols = column_names(&conn, t);
            let rows = dump(&conn, t, &cols);
            (t.clone(), (cols, rows))
        })
        .collect();

    // Step 1, exactly as Database::initialize does it.
    conn.execute_batch(SCHEMA_SQL)
        .expect("SCHEMA_SQL must replay cleanly against an existing database");

    // Step 2.
    migrations::migrate(&mut conn).expect("migrations must succeed on the startup path");
    assert_eq!(get_version(&conn).unwrap(), SCHEMA_VERSION);

    for (table, (old_cols, old_rows)) in &before {
        let new_rows = dump(&conn, table, old_cols);
        assert_rows_preserved(table, old_rows, &new_rows);
    }

    // Idempotent: a second launch changes nothing.
    let schema_after_first = schema_objects(&conn);
    conn.execute_batch(SCHEMA_SQL).unwrap();
    migrations::migrate(&mut conn).unwrap();
    assert_eq!(
        schema_after_first,
        schema_objects(&conn),
        "a second launch changed the schema"
    );
}

/// Smoke test for what migration 5 actually created: the tables exist, the
/// referential integrity the plan relies on is live, and deleting a character
/// nulls `segments.speaker_id` rather than deleting the segment.
#[test]
fn v5_objects_exist_and_behave() {
    if SCHEMA_VERSION < 5 {
        return;
    }

    let dir = TempDir::new().unwrap();
    let mut conn = open(dir.path(), "legacy.db");
    build_legacy_v4(&mut conn);
    populate(&conn);
    migrations::migrate(&mut conn).unwrap();

    for t in [
        "characters",
        "character_phases",
        "character_aliases",
        "project_characters",
        "character_phase_boundaries",
    ] {
        assert!(
            !table_info(&conn, t).is_empty(),
            "migration 5 did not create {}",
            t
        );
    }

    for c in [
        "speaker_raw",
        "speaker_id",
        "speaker_source",
        "phase_id",
        "phase_source",
    ] {
        assert!(
            column_names(&conn, "segments").contains(&c.to_string()),
            "segments.{} missing",
            c
        );
    }
    for c in ["voice_character_key", "voice_phase_key"] {
        assert!(
            column_names(&conn, "translation_units").contains(&c.to_string()),
            "translation_units.{} missing",
            c
        );
    }

    conn.execute_batch(
        r#"
        INSERT INTO characters (id, key, name) VALUES ('char-1', 'tokimeki-4/miyako', 'Miyako');
        INSERT INTO character_phases (id, character_id, key, phase_index, name)
            VALUES ('ph-1', 'char-1', 'p1-tsundere', 0, 'Phase 1');
        INSERT INTO character_phases (id, character_id, key, phase_index, name)
            VALUES ('ph-3', 'char-1', 'p3-yandere', 2, 'Phase 3');
        INSERT INTO character_aliases (id, character_id, project_id, alias, alias_normalized)
            VALUES ('al-1', 'char-1', 'proj-1', 'Miyako', 'miyako');
        INSERT INTO project_characters (project_id, character_id, default_phase_id)
            VALUES ('proj-1', 'char-1', 'ph-1');
        INSERT INTO character_phase_boundaries (id, project_id, file_id, character_id, phase_id, from_idx, note, decided_by)
            VALUES ('b-1', 'proj-1', 'file-1', 'char-1', 'ph-3', 2, 'the reveal', 'human');
        UPDATE segments SET speaker_raw = 'Miyako', speaker_id = 'char-1',
                            speaker_source = 'alias', phase_id = 'ph-3', phase_source = 'boundary'
            WHERE id = 'seg-1';
        UPDATE translation_units SET voice_character_key = 'tokimeki-4/miyako',
                                     voice_phase_key = 'p3-yandere'
            WHERE id = 'tu-1';
        "#,
    )
    .expect("v5 tables must accept representative rows");

    // A phase key is unique per character...
    assert!(
        conn.execute(
            "INSERT INTO character_phases (id, character_id, key, phase_index, name)
             VALUES ('ph-dup', 'char-1', 'p1-tsundere', 9, 'dup')",
            [],
        )
        .is_err(),
        "UNIQUE (character_id, key) is not enforced"
    );

    // ...one alias resolves to at most one character within a project...
    assert!(
        conn.execute(
            "INSERT INTO character_aliases (id, character_id, project_id, alias, alias_normalized)
             VALUES ('al-dup', 'char-1', 'proj-1', 'MIYAKO', 'miyako')",
            [],
        )
        .is_err(),
        "idx_ca_unique is not enforced"
    );

    // ...and boundaries are unique per (file, character, from_idx).
    assert!(
        conn.execute(
            "INSERT INTO character_phase_boundaries (id, project_id, file_id, character_id, phase_id, from_idx)
             VALUES ('b-dup', 'proj-1', 'file-1', 'char-1', 'ph-1', 2)",
            [],
        )
        .is_err(),
        "UNIQUE (file_id, character_id, from_idx) is not enforced"
    );

    // decided_by is constrained to the two documented values.
    assert!(
        conn.execute(
            "INSERT INTO character_phase_boundaries (id, project_id, file_id, character_id, phase_id, from_idx, decided_by)
             VALUES ('b-bad', 'proj-1', 'file-1', 'char-1', 'ph-1', 7, 'vibes')",
            [],
        )
        .is_err(),
        "decided_by CHECK is not enforced"
    );

    // Deleting a character must null the segment's attribution, never remove
    // the segment or its translation.
    conn.execute("DELETE FROM characters WHERE id = 'char-1'", [])
        .unwrap();
    let (target, speaker_id, speaker_raw, phase_id): (String, Value, Value, Value) = conn
        .query_row(
            "SELECT target, speaker_id, speaker_raw, phase_id FROM segments WHERE id = 'seg-1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap();
    assert_eq!(target, "Hello", "the translation must survive");
    assert_eq!(speaker_id, Value::Null, "speaker_id must be set to NULL");
    assert_eq!(phase_id, Value::Null, "phase_id must be set to NULL");
    assert_eq!(
        speaker_raw,
        Value::Text("Miyako".into()),
        "the raw speaker tag is evidence and must be kept"
    );

    // The TU keeps its voice scope: it is text, not a foreign key, precisely
    // so that deleting a character cannot silently unscope it.
    let (ck, pk): (Value, Value) = conn
        .query_row(
            "SELECT voice_character_key, voice_phase_key FROM translation_units WHERE id = 'tu-1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(ck, Value::Text("tokimeki-4/miyako".into()));
    assert_eq!(pk, Value::Text("p3-yandere".into()));
}

// ============================================================
// B1 / schema v6 operation foundation
// ============================================================

#[test]
fn v6_migration_preserves_v5_rows_and_initializes_revision_state() {
    let dir = TempDir::new().unwrap();
    let mut conn = open(dir.path(), "legacy-v5.db");
    build_legacy_v4(&mut conn);
    populate(&conn);
    migrations::migrate_to(&mut conn, 5).unwrap();

    let segment_columns = column_names(&conn, "segments");
    let segment_rows = dump(&conn, "segments", &segment_columns);
    let revision_columns = column_names(&conn, "segment_revisions");
    let revision_rows = dump(&conn, "segment_revisions", &revision_columns);

    migrations::migrate_to(&mut conn, 6).expect("v5 -> v6 migration must succeed");
    assert_eq!(get_version(&conn).unwrap(), 6);

    assert_rows_preserved(
        "segments",
        &segment_rows,
        &dump(&conn, "segments", &segment_columns),
    );
    assert_rows_preserved(
        "segment_revisions",
        &revision_rows,
        &dump(&conn, "segment_revisions", &revision_columns),
    );

    let tokens: Vec<Vec<Value>> = dump(&conn, "segments", &["edit_revision".to_string()]);
    assert_eq!(
        tokens,
        vec![vec![Value::Integer(0)]; segment_rows.len()],
        "every legacy segment must start from a deterministic revision token",
    );

    let provenance = dump(
        &conn,
        "segment_revisions",
        &["operation_id".to_string(), "edit_revision".to_string()],
    );
    assert_eq!(
        provenance,
        vec![vec![Value::Null, Value::Null]; revision_rows.len()],
        "legacy history must remain present without invented operation provenance",
    );

    for table in ["operations", "operation_changes", "edit_drafts"] {
        let count: i64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0, "{table} must start empty after migration");
    }
}

#[test]
fn v6_operation_schema_enforces_identity_history_and_draft_constraints() {
    let dir = TempDir::new().unwrap();
    let mut conn = open(dir.path(), "legacy-v5.db");
    build_legacy_v5(&mut conn);
    migrations::migrate_to(&mut conn, 6).expect("v5 -> v6 migration must succeed");

    conn.execute_batch(
        r#"
        INSERT INTO operations
            (id, kind, actor_id, request_schema, request_sha256, request_json,
             outcome_json, created_at, committed_at)
        VALUES
            ('op-1', 'edit_segment', 'desktop:local', 1, 'abc', '{}',
             '{"applied":true}', '2026-09-06 00:00:00', '2026-09-06 00:00:01');

        INSERT INTO operation_changes
            (operation_id, ordinal, entity_kind, entity_id, before_revision,
             after_revision, before_json, after_json)
        VALUES
            ('op-1', 0, 'segment', 'seg-1', 0, 1,
             '{"target":"old"}', '{"target":"new"}');

        INSERT INTO edit_drafts
            (client_id, project_id, segment_id, base_revision, generation,
             latest_target, pending_operation_id, pending_generation,
             pending_request_json, state, updated_at)
        VALUES
            ('desktop-1', 'proj-1', 'missing-after-reimport', 3, 8,
             'recover me', NULL, NULL, NULL, 'dirty', '2026-09-06 00:00:02');
        "#,
    )
    .expect("valid operation, change, and recoverable dangling draft must insert");

    assert!(
        conn.execute(
            "INSERT INTO operations
             (id, kind, actor_id, request_schema, request_sha256, request_json,
              outcome_json, created_at, committed_at)
             VALUES ('op-1', 'edit_segment', 'cli:local', 1, 'def', '{}', '{}', 'x', 'x')",
            [],
        )
        .is_err(),
        "operation identity must be unique",
    );
    assert!(
        conn.execute(
            "INSERT INTO operation_changes
             (operation_id, ordinal, entity_kind, entity_id)
             VALUES ('op-1', 0, 'segment', 'seg-2')",
            [],
        )
        .is_err(),
        "one operation ordinal must identify exactly one change",
    );
    assert!(
        conn.execute(
            "INSERT INTO operation_changes
             (operation_id, ordinal, entity_kind, entity_id)
             VALUES ('missing-op', 0, 'segment', 'seg-1')",
            [],
        )
        .is_err(),
        "change history must belong to a durable operation",
    );
    assert!(
        conn.execute(
            "INSERT INTO edit_drafts
             (client_id, project_id, segment_id, base_revision, generation,
              latest_target, state, updated_at)
             VALUES ('desktop-2', 'proj-1', 'seg-1', 0, 1, 'x', 'lost', 'x')",
            [],
        )
        .is_err(),
        "draft state must use the recovery state machine vocabulary",
    );
    assert!(
        conn.execute("UPDATE segments SET edit_revision = -1 WHERE id = 'seg-1'", [])
            .is_err(),
        "revision tokens cannot become negative",
    );

    conn.execute(
        "INSERT INTO segment_revisions
         (id, segment_id, version, target_text, source_type, operation_id, edit_revision)
         VALUES ('sr-v6', 'seg-1', 3, 'new', 'human', 'op-1', 1)",
        [],
    )
    .unwrap();
    assert!(
        conn.execute(
            "INSERT INTO segment_revisions
             (id, segment_id, version, target_text, source_type)
             VALUES ('sr-v6-duplicate', 'seg-1', 3, 'duplicate', 'human')",
            [],
        )
        .is_err(),
        "a segment revision version must be unique per segment",
    );
}

#[test]
fn v6_duplicate_legacy_revision_failure_rolls_back_every_schema_change() {
    let dir = TempDir::new().unwrap();
    let mut conn = open(dir.path(), "duplicate-v5.db");
    build_legacy_v4(&mut conn);
    populate(&conn);
    migrations::migrate_to(&mut conn, 5).unwrap();
    conn.execute(
        "INSERT INTO segment_revisions
         (id, segment_id, version, target_text, source_type)
         VALUES ('sr-duplicate', 'seg-1', 2, 'duplicate legacy version', 'human')",
        [],
    )
    .unwrap();

    let before_schema = schema_objects(&conn);
    let revision_columns = column_names(&conn, "segment_revisions");
    let before_revisions = dump(&conn, "segment_revisions", &revision_columns);

    let error = migrations::migrate(&mut conn)
        .expect_err("duplicate legacy versions must stop migration");
    let message = error.to_string();
    assert!(
        message.contains("segment")
            && message.contains("seg-1")
            && message.contains("version 2")
            && message.contains("duplicate"),
        "migration error must identify the repair needed: {message}",
    );

    assert_eq!(get_version(&conn).unwrap(), 5, "failed v6 must not be recorded");
    assert_eq!(schema_objects(&conn), before_schema, "failed v6 changed the schema");
    assert_eq!(
        dump(
            &conn,
            "segment_revisions",
            &revision_columns,
        ),
        before_revisions,
        "failed v6 changed legacy revision rows",
    );
    assert!(!column_names(&conn, "segments").contains(&"edit_revision".to_string()));
    for table in ["operations", "operation_changes", "edit_drafts"] {
        assert!(table_info(&conn, table).is_empty(), "failed v6 left {table} behind");
    }

    let backups_dir = dir.path().join("backups");
    let snapshots: Vec<_> = std::fs::read_dir(&backups_dir)
        .expect("failed migration must retain a pre-v6 recovery snapshot")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("pre-v6-") && name.ends_with(".db"))
        })
        .collect();
    assert_eq!(snapshots.len(), 1, "expected one pre-v6 snapshot: {snapshots:?}");

    let snapshot = Connection::open(&snapshots[0]).expect("reopen pre-v6 recovery snapshot");
    assert_eq!(get_version(&snapshot).unwrap(), 5);
    assert_eq!(
        dump(&snapshot, "segment_revisions", &revision_columns),
        before_revisions,
        "recovery snapshot did not preserve duplicate legacy history",
    );
}

#[test]
fn current_schema_replay_does_not_mutate_a_v5_database_before_migration() {
    let dir = TempDir::new().unwrap();
    let mut conn = open(dir.path(), "startup-v5.db");
    build_legacy_v5(&mut conn);
    let before = schema_objects(&conn);

    conn.execute_batch(SCHEMA_SQL)
        .expect("startup schema replay must be safe before v6 migration");

    assert_eq!(
        schema_objects(&conn),
        before,
        "SCHEMA_SQL created v6 objects before the transactional migration",
    );
    assert_eq!(get_version(&conn).unwrap(), 5);
}

/// Risk 1: a versioned snapshot must exist before any schema change, and
/// `prune_old_backups` must not be able to reach it (it only matches the
/// `housecat-` prefix).
#[test]
fn migration_writes_a_versioned_pre_migration_snapshot() {
    use housecat_core::db::backup;

    let dir = TempDir::new().unwrap();
    let mut conn = open(dir.path(), "housecat.db");
    build_legacy_v4(&mut conn);
    populate(&conn);

    if SCHEMA_VERSION == 4 {
        // Nothing to migrate yet; the snapshot only fires on a real upgrade.
        return;
    }

    migrations::migrate(&mut conn).unwrap();

    let backups_dir = dir.path().join("backups");
    let expected_prefix = format!("pre-v{}-", SCHEMA_VERSION);
    let snapshots: Vec<String> = std::fs::read_dir(&backups_dir)
        .expect("backups/ must be created next to the database")
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.starts_with(&expected_prefix) && n.ends_with(".db"))
        .collect();
    assert_eq!(
        snapshots.len(),
        1,
        "expected exactly one {}*.db snapshot, found {:?}",
        expected_prefix,
        snapshots
    );

    // The snapshot is a real, readable database still at the old version.
    let snap = Connection::open(backups_dir.join(&snapshots[0])).unwrap();
    assert_eq!(get_version(&snap).unwrap(), 4, "snapshot must predate the migration");
    let seg_count: i64 = snap
        .query_row("SELECT COUNT(*) FROM segments", [], |r| r.get(0))
        .unwrap();
    assert_eq!(seg_count, 4, "snapshot must contain the pre-migration data");
    drop(snap);

    // Rotation must not be able to delete it, even with keep = 0.
    for i in 0..3 {
        std::fs::write(
            backups_dir.join(format!("housecat-2020010{}-000000.db", i + 1)),
            b"rotating",
        )
        .unwrap();
    }
    let db_file = dir.path().join("housecat.db");
    backup::backup_on_startup(&db_file, &backups_dir, 0).unwrap();
    assert!(
        backups_dir.join(&snapshots[0]).exists(),
        "pre-migration snapshot must be exempt from backup rotation"
    );
}

// ============================================================
// 3. Fresh vs migrated parity
// ============================================================

/// Compares two schemas and returns the set of object names that differ.
fn divergent_objects(fresh: &Connection, migrated: &Connection) -> BTreeSet<String> {
    let a = schema_objects(fresh);
    let b = schema_objects(migrated);

    let mut differing = BTreeSet::new();

    let names: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    for name in names {
        let bare = name.split_once(':').map(|(_, n)| n).unwrap_or(name).to_string();
        match (a.get(name), b.get(name)) {
            (Some(x), Some(y)) if x == y => {}
            (Some(x), Some(y)) => {
                eprintln!("DIVERGENCE {}\n  fresh:    {}\n  migrated: {}", name, x, y);
                differing.insert(bare);
            }
            (Some(x), None) => {
                eprintln!("DIVERGENCE {} missing from migrated db\n  fresh: {}", name, x);
                differing.insert(bare);
            }
            (None, Some(y)) => {
                eprintln!("DIVERGENCE {} missing from fresh db\n  migrated: {}", name, y);
                differing.insert(bare);
            }
            (None, None) => unreachable!(),
        }
    }

    // pragma_table_info is the check that actually matters for the Rust code:
    // column names, order, types, nullability and defaults.
    let tables: BTreeSet<String> = user_tables(fresh)
        .into_iter()
        .chain(user_tables(migrated))
        .collect();
    for t in tables {
        let x = table_info(fresh, &t);
        let y = table_info(migrated, &t);
        if x != y {
            eprintln!(
                "DIVERGENCE pragma_table_info({})\n  fresh:    {:?}\n  migrated: {:?}",
                t, x, y
            );
            differing.insert(t);
        }
    }

    differing
}

#[test]
fn fresh_and_migrated_schemas_agree() {
    let dir = TempDir::new().unwrap();

    let mut fresh = open(dir.path(), "fresh.db");
    build_fresh(&mut fresh);

    let mut migrated = open(dir.path(), "migrated.db");
    build_legacy_v4(&mut migrated);
    migrations::migrate(&mut migrated).unwrap();

    assert_eq!(get_version(&fresh).unwrap(), SCHEMA_VERSION);
    assert_eq!(get_version(&migrated).unwrap(), SCHEMA_VERSION);

    let differing = divergent_objects(&fresh, &migrated);
    let known: BTreeSet<String> = KNOWN_DIVERGENCES.iter().map(|s| s.to_string()).collect();
    let new_divergences: Vec<&String> = differing.difference(&known).collect();

    assert!(
        new_divergences.is_empty(),
        "the dual-DDL idiom has drifted: {:?} differ between a fresh database \
         and one migrated up from v4. Fix SCHEMA_SQL or the migration arm so \
         they produce identical DDL (see the DIVERGENCE lines above).",
        new_divergences
    );
}

/// Documents the divergence that already existed before Milestone B: migration
/// 3 creates `translation_prompts.model_target` as
/// `TEXT NOT NULL DEFAULT 'any' CHECK (model_target IN (...))`, while
/// `SCHEMA_SQL` declares a plain nullable `TEXT`. Databases created before
/// migration 3 therefore reject any `model_target` outside that list; freshly
/// created ones accept anything.
///
/// Left unfixed deliberately (repairing it means rebuilding the table). If it
/// ever *is* fixed, this test fails — remove the entry from
/// `KNOWN_DIVERGENCES` at that point.
#[test]
fn known_preexisting_divergence_translation_prompts_model_target() {
    let dir = TempDir::new().unwrap();

    let mut fresh = open(dir.path(), "fresh.db");
    build_fresh(&mut fresh);

    let mut migrated = open(dir.path(), "migrated.db");
    build_legacy_v4(&mut migrated);
    migrations::migrate(&mut migrated).unwrap();

    let fresh_sql = schema_objects(&fresh)["table:translation_prompts"].clone();
    let migrated_sql = schema_objects(&migrated)["table:translation_prompts"].clone();

    assert!(
        !fresh_sql.contains("CHECK(model_target"),
        "SCHEMA_SQL now has the model_target CHECK; drop 'translation_prompts' \
         from KNOWN_DIVERGENCES"
    );
    assert!(
        migrated_sql.contains("CHECK(model_target"),
        "migration 3 no longer emits the model_target CHECK; drop \
         'translation_prompts' from KNOWN_DIVERGENCES"
    );

    // The behavioral consequence, stated plainly: a model_target outside
    // migration 3's hard-coded list is accepted by a freshly created database
    // and rejected by an upgraded one.
    let insert = "INSERT INTO translation_prompts (id, name, model_target, system_prompt, user_template) \
                  VALUES ('x', 'x', 'gpt-4', 's', 'u')";
    fresh
        .execute(insert, [])
        .expect("a fresh database accepts any model_target");
    assert!(
        migrated.execute(insert, []).is_err(),
        "an upgraded database should reject model_target = 'gpt-4' (migration 3's CHECK)"
    );

    // And the column is NOT NULL only in the upgraded database.
    let insert_null = "INSERT INTO translation_prompts (id, name, model_target, system_prompt, user_template) \
                       VALUES ('y', 'y', NULL, 's', 'u')";
    fresh
        .execute(insert_null, [])
        .expect("a fresh database accepts a NULL model_target");
    assert!(
        migrated.execute(insert_null, []).is_err(),
        "an upgraded database should reject a NULL model_target"
    );
}
