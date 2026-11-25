//! Database migrations

use rusqlite::{
    params_from_iter, types::Value as SqlValue, Connection, OptionalExtension, TransactionBehavior,
};
use sha2::{Digest, Sha256};
use std::fs;
use std::fs::File;
use std::path::{Path, PathBuf};
use thiserror::Error;

use super::schema::{declared_schema, DeclaredObject, DeclaredSchema, SCHEMA_VERSION};

#[path = "migration_v11.rs"]
pub mod v11;
pub use v11::{
    pre_v11_path, snapshot_pre_v11, stored_v11_report, v11_report_path, write_v11_report_file, StoredReport, V11Report,
};

#[derive(Error, Debug)]
pub enum MigrationError {
    #[error("Database error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("Migration {0} failed: {1}")]
    MigrationFailed(i32, String),

    #[error("Schema convergence failed: {0}")]
    Convergence(String),

    #[error("Cannot downgrade from version {0} to {1}")]
    CannotDowngrade(i32, i32),

    #[error("Failed to back up database before migration: {0}")]
    Backup(#[source] std::io::Error),

    #[error("Cannot back up an in-memory database")]
    InMemoryBackup,
}

pub type MigrationResult<T> = Result<T, MigrationError>;

/// Get current database schema version
pub fn get_version(conn: &Connection) -> MigrationResult<i32> {
    let version: i32 = conn
        .query_row("SELECT MAX(version) FROM schema_version", [], |row| {
            row.get(0)
        })
        .unwrap_or(0);

    Ok(version)
}

/// Run all pending migrations
pub fn migrate(conn: &mut Connection) -> MigrationResult<()> {
    migrate_transaction(conn)
}

const ORPHAN_CHARACTER_PROJECT_ID: &str = "00000000-0000-0000-0000-000000000001";

fn ensure_orphan_project(conn: &Connection) -> MigrationResult<()> {
    let existing: Option<(String, String)> = conn
        .query_row(
            "SELECT name, settings FROM projects WHERE id=?1",
            [ORPHAN_CHARACTER_PROJECT_ID],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    if let Some((name, settings)) = existing {
        if name != "Recovered character cards (unassigned)"
            || settings != r#"{"housecat_orphan":true}"#
        {
            return Err(MigrationError::MigrationFailed(
                3,
                "reserved orphan character-card project id is already in use".into(),
            ));
        }
        return Ok(());
    }
    let mut stmt = conn.prepare("PRAGMA table_info(\"projects\")")?;
    let columns = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<Result<Vec<_>, _>>()?;
    let mut values = Vec::with_capacity(columns.len());
    for column in &columns {
        values.push(match column.as_str() {
            "id" => SqlValue::Text(ORPHAN_CHARACTER_PROJECT_ID.into()),
            "name" => SqlValue::Text("Recovered character cards (unassigned)".into()),
            "source_lang" | "target_lang" => SqlValue::Text("und".into()),
            "created_at" | "modified_at" => SqlValue::Text("1970-01-01T00:00:00Z".into()),
            "path" => SqlValue::Text(String::new()),
            "settings" => SqlValue::Text(r#"{"housecat_orphan":true}"#.into()),
            "stats" => SqlValue::Text("{}".into()),
            "client_id" => SqlValue::Null,
            _ => {
                return Err(MigrationError::MigrationFailed(
                    3,
                    format!("unsupported projects column: {column}"),
                ))
            }
        });
    }
    let quoted = columns
        .iter()
        .map(|column| quote_identifier(column))
        .collect::<MigrationResult<Vec<_>>>()?
        .join(",");
    let placeholders = (1..=columns.len())
        .map(|index| format!("?{index}"))
        .collect::<Vec<_>>()
        .join(",");
    conn.execute(
        &format!("INSERT INTO projects ({quoted}) VALUES ({placeholders})"),
        params_from_iter(values),
    )?;
    Ok(())
}

/// Migrate a file-backed database, creating a durable copy before changing it.
/// The backup is named `database.bak-v<N>` where N is the current schema version.
pub fn migrate_with_backup(conn: &mut Connection, database_path: &Path) -> MigrationResult<()> {
    let current = get_version(conn)?;
    let requires_compatibility_repair = if current == SCHEMA_VERSION {
        requires_compatibility_mutation(conn)?
    } else {
        false
    };
    // Older/newer lineage handling remains unchanged; only a current-version
    // database needs the read-only shape predicate to reveal a repair.
    if current < SCHEMA_VERSION || (current == SCHEMA_VERSION && requires_compatibility_repair) {
        create_migration_backup(conn, database_path, current)?;
    }
    // The v11 step is one-way; `<db>.pre-v11` is the way back, taken before
    // anything changes and never overwritten.
    if current < v11::V11 && database_path != Path::new(":memory:") {
        snapshot_pre_v11(conn, database_path)?;
    }
    migrate_transaction(conn)
}

/// Read-only admission predicate for mutations performed while bringing a
/// current-version database to the runtime compatibility shape.  Keep this in
/// one place so startup and explicit migration both snapshot before any DDL.
pub fn requires_compatibility_mutation(conn: &Connection) -> MigrationResult<bool> {
    let version = get_version(conn)?;
    let requires_dispatch_ledger_repair = match version {
        9 => classify_dispatch_ledger_compatibility(conn)?.requires_mutation(),
        // 10 and every later version: the ledger and presence objects must
        // already be whole; only a missing one is convergence's to add.
        v if v >= 10 => {
            require_complete_dispatch_ledger(conn)?;
            validate_target_presence_shapes(conn)?;
            false
        }
        _ => false,
    };
    Ok(requires_legacy_character_card_repair(conn)?
        || schema_divergence(conn)?.requires_mutation()
        || requires_tm_link_adoption(conn)?
        || requires_glossary_link_adoption(conn)?
        || requires_document_variant_adoption(conn)?
        || requires_dispatch_ledger_repair)
}

fn migrate_transaction(conn: &mut Connection) -> MigrationResult<()> {
    let current = get_version(conn)?;
    if current > SCHEMA_VERSION {
        return Err(MigrationError::CannotDowngrade(current, SCHEMA_VERSION));
    }
    // The v11 step rebuilds `translation_memories` to widen its CHECK, and
    // dropping the old table with foreign keys on would cascade into every
    // translation unit. Foreign keys can only be switched outside a
    // transaction, so they are off for the whole open transaction and on
    // again afterwards, whatever happened; the step counts violations before
    // and after and refuses to commit any it caused.
    let foreign_keys_off = current < v11::V11 && v11::tm_type_check_needs_widening(conn)?;
    if !foreign_keys_off {
        return migrate_transaction_inner(conn, current, false);
    }
    conn.execute_batch("PRAGMA foreign_keys = OFF;")?;
    let result = migrate_transaction_inner(conn, current, true);
    let restored = conn.execute_batch("PRAGMA foreign_keys = ON;");
    result?;
    restored?;
    Ok(())
}

fn migrate_transaction_inner(conn: &mut Connection, current: i32, foreign_keys_off: bool) -> MigrationResult<()> {

    // Diagnostics go to stderr, never stdout: the headless binary prints JSON
    // on stdout and speaks JSON-RPC there, so a stray line is a protocol error.
    eprintln!("Database schema version: current={current}, target={SCHEMA_VERSION}");

    if current > SCHEMA_VERSION {
        return Err(MigrationError::CannotDowngrade(current, SCHEMA_VERSION));
    }

    // Classify a current database before opening the mutation transaction.
    // In particular, a missing v9 installation marker is ambiguous and must
    // fail before convergence can recreate the ledger tables and make the
    // database appear valid. Objects that are merely *missing* at v10 are
    // convergence's job; only a wrong-shaped one is refused here.
    let dispatch_ledger_plan = match current {
        9 => Some(classify_dispatch_ledger_compatibility(conn)?),
        v if v >= 10 => {
            require_complete_dispatch_ledger(conn)?;
            validate_target_presence_shapes(conn)?;
            None
        }
        _ => None,
    };

    // Convergence and every pending data step share one transaction, so a
    // later failure cannot leave DDL or data changes behind. IMMEDIATE also
    // prevents operation writes from racing migration 9's legacy snapshot and
    // installation/version publication.
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let violations_before = if foreign_keys_off { Some(v11::fk_violations(&tx)?) } else { None };
    // SCHEMA_SQL's tables, then every declared column a live table lacks,
    // then indexes and triggers. This runs on every open, whatever the
    // recorded version says: a version stamp is not proof of shape.
    let converged = converge_schema(&tx)?;
    // One-shot data adoption: `project_tm_links` is the authority for which
    // memories a project has, and until L04-06 nothing outside tests wrote it.
    // Every project in the wild records its memories in `settings.tm_ids`
    // instead. This runs on every open because it is keyed by *shape*, not by
    // a version number — a v10 database written before this slice is at the
    // current version and still needs adopting — and it is idempotent, so the
    // second open finds nothing to do.
    adopt_settings_tm_links(&tx)?;
    // The same one-shot data adoption on the terminology side: with L05-04,
    // `project_glossary_links` is the authority for which glossaries a project
    // has, and until then nothing outside archive restore wrote it while
    // `services::qa` read `settings.glossary_ids`. Keyed by shape for the same
    // reason as the memories above, and idempotent for the same reason.
    adopt_settings_glossary_links(&tx)?;
    // The same shape-keyed one-shot adoption for editable plural forms
    // (L08-04). Until this slice, `msgstr[N]` for N>0 lived only in
    // `SegmentMetadata.properties`, where it had no mutation identity,
    // selection, receipt, conflict behaviour or history — so it was not
    // editable at all. `document_variants` is now the authority; this adopts
    // every PO segment that has no `document_units` row yet.
    //
    // Keyed by shape for the same reason as the two above: every database in
    // the wild is already at the current version, so a version-keyed arm
    // would never fire. Idempotent for the same reason: the second open finds
    // every unit indexed.
    adopt_document_variants(&tx)?;
    if dispatch_ledger_plan.is_some() {
        // Convergence has put back whatever additive ledger object the plan
        // found missing; the data must still agree with the ledger.
        validate_dispatch_ledger_data(&tx, true, true)?;
    }
    if current >= 10 {
        // Migration 10 has run; its objects must be whole whatever later
        // step is pending (convergence has put back any that were missing).
        require_complete_dispatch_ledger(&tx)?;
        validate_target_presence_objects(&tx)?;
    }
    if current == SCHEMA_VERSION {
        tx.commit()?;
        eprintln!("Database is up to date, no migrations needed");
        return Ok(());
    }
    eprintln!(
        "Running migrations from {} to {}",
        current + 1,
        SCHEMA_VERSION
    );
    for version in (current + 1)..=SCHEMA_VERSION {
        run_migration_step(&tx, version, &converged, current)?;
        if version >= 9 {
            require_complete_dispatch_ledger(&tx)?;
        }
    }
    if let Some(before) = violations_before {
        let after = v11::fk_violations(&tx)?;
        if after > before {
            return Err(MigrationError::MigrationFailed(
                v11::V11,
                format!("the upgrade would leave {} foreign-key violations it did not find", after - before),
            ));
        }
    }
    tx.commit()?;

    Ok(())
}

// ============================================================================
// One-shot data step: adopt hidden PO plural metadata into `document_variants`
// ============================================================================

/// Read-only: is there a PO segment whose plural forms are recorded only in
/// its metadata? Folded into [`requires_compatibility_mutation`] so a
/// file-backed database is snapshotted before adoption writes to it.
pub fn requires_document_variant_adoption(conn: &Connection) -> MigrationResult<bool> {
    if !table_exists(conn, "segments")?
        || !table_exists(conn, "project_files")?
        || !table_exists(conn, "document_units")?
    {
        return Ok(false);
    }
    Ok(conn.query_row(
        "SELECT EXISTS(
             SELECT 1 FROM segments s
             JOIN project_files f ON f.id = s.file_id
             WHERE lower(f.format) IN ('po', 'pot')
               AND NOT EXISTS (SELECT 1 FROM document_units u WHERE u.unit_id = s.id)
         )",
        [],
        |row| row.get(0),
    )?)
}

/// Give every not-yet-indexed PO segment a real unit and real variants.
///
/// The work itself belongs to `services::variant`, which is the single
/// authority for what a variant is; calling it here rather than copying it
/// keeps one implementation, exactly as the front ends do.
pub fn adopt_document_variants(conn: &Connection) -> MigrationResult<usize> {
    if !requires_document_variant_adoption(conn)? {
        return Ok(0);
    }
    let indexed = crate::services::variant::adopt_unindexed_po_units(conn)
        .map_err(|error| MigrationError::Convergence(format!("document variant adoption: {error}")))?;
    if indexed > 0 {
        eprintln!(
            "Document variant adoption: indexed {indexed} PO segment(s) whose plural forms were metadata only"
        );
    }
    Ok(indexed)
}

// ============================================================================
// One-shot data step: adopt `settings.tm_ids` into `project_tm_links`
// ============================================================================

/// What adoption would insert: for each project, the memories its settings
/// name, in array order, deduplicated, restricted to memories that exist.
///
/// A project that already has **any** `project_tm_links` row is skipped
/// entirely. The packet's rule is "must not disturb a project that already has
/// links", and per-link topping-up would do exactly that: a translator who
/// deliberately unlinked one of the memories their settings blob still names
/// would have it silently put back on the next open. Adoption is for projects
/// the links mechanism has never seen.
///
/// `read_only` is `false` for every adopted link, because a JSON array of ids
/// cannot express otherwise; inventing a restriction nobody stated would be
/// worse than recording none.
fn plan_tm_link_adoption(conn: &Connection) -> MigrationResult<Vec<(String, Vec<String>)>> {
    if !table_exists(conn, "projects")?
        || !table_exists(conn, "project_tm_links")?
        || !table_exists(conn, "translation_memories")?
    {
        return Ok(Vec::new());
    }
    let mut stmt = conn.prepare(
        r#"
        SELECT p.id, p.settings
        FROM projects p
        WHERE NOT EXISTS (
            SELECT 1 FROM project_tm_links l WHERE l.project_id = p.id
        )
        ORDER BY p.id
        "#,
    )?;
    let candidates = stmt
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);

    let mut known = conn.prepare("SELECT EXISTS(SELECT 1 FROM translation_memories WHERE id = ?1)")?;
    let mut plan = Vec::new();
    for (project_id, settings) in candidates {
        let Some(settings) = settings else { continue };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&settings) else {
            // A settings blob that is not JSON is somebody else's problem; it
            // is not this step's business to reject a database over it.
            continue;
        };
        let Some(ids) = value.get("tm_ids").and_then(serde_json::Value::as_array) else {
            continue;
        };
        let mut adopted: Vec<String> = Vec::new();
        for id in ids {
            let Some(id) = id.as_str() else { continue };
            if adopted.iter().any(|seen| seen == id) {
                continue;
            }
            let exists: bool = known.query_row([id], |row| row.get(0))?;
            if !exists {
                // A memory the settings name but the database does not have
                // cannot be linked: the foreign key would refuse it, and a
                // dangling id is not a relationship.
                eprintln!(
                    "TM link adoption: project {project_id} names memory {id}, which does not exist; skipping it"
                );
                continue;
            }
            adopted.push(id.to_string());
        }
        if !adopted.is_empty() {
            plan.push((project_id, adopted));
        }
    }
    Ok(plan)
}

/// Read-only: is there a project whose memories are recorded only in its
/// settings blob? Folded into [`requires_compatibility_mutation`] so a
/// file-backed database is snapshotted before adoption writes to it.
pub fn requires_tm_link_adoption(conn: &Connection) -> MigrationResult<bool> {
    Ok(!plan_tm_link_adoption(conn)?.is_empty())
}

/// Adopt every project's `settings.tm_ids` into `project_tm_links`, in array
/// order, `priority` ascending from 0 and `read_only = false`.
///
/// Returns the number of link rows written. Idempotent: a second call finds
/// every project already linked and writes nothing.
pub fn adopt_settings_tm_links(conn: &Connection) -> MigrationResult<usize> {
    let plan = plan_tm_link_adoption(conn)?;
    if plan.is_empty() {
        return Ok(0);
    }
    let mut insert = conn.prepare(
        "INSERT OR IGNORE INTO project_tm_links (project_id, tm_id, priority, read_only)
         VALUES (?1, ?2, ?3, 0)",
    )?;
    let mut written = 0usize;
    for (project_id, tm_ids) in &plan {
        for (priority, tm_id) in tm_ids.iter().enumerate() {
            written += insert.execute(rusqlite::params![project_id, tm_id, priority as i64])?;
        }
    }
    eprintln!(
        "TM link adoption: adopted {written} memory link(s) across {} project(s) from settings.tm_ids",
        plan.len()
    );
    Ok(written)
}

// ============================================================================
// One-shot data step: adopt `settings.glossary_ids` into
// `project_glossary_links`
// ============================================================================

/// What glossary adoption would insert: for each project, the glossaries its
/// settings name, in array order, deduplicated, restricted to glossaries that
/// exist.
///
/// The mirror image of [`plan_tm_link_adoption`], and it obeys the same rule: a
/// project that already has **any** `project_glossary_links` row is skipped
/// entirely, so a deliberate unlink is never undone by the next open.
///
/// There is no `read_only` to record here and none is invented.
/// `project_glossary_links` has `priority` and nothing else, because a project
/// has no write path into a glossary — there is nothing for such a flag to
/// protect, and adding one to make the two tables look alike would be symmetry
/// for its own sake.
fn plan_glossary_link_adoption(conn: &Connection) -> MigrationResult<Vec<(String, Vec<String>)>> {
    if !table_exists(conn, "projects")?
        || !table_exists(conn, "project_glossary_links")?
        || !table_exists(conn, "glossaries")?
    {
        return Ok(Vec::new());
    }
    let mut stmt = conn.prepare(
        r#"
        SELECT p.id, p.settings
        FROM projects p
        WHERE NOT EXISTS (
            SELECT 1 FROM project_glossary_links l WHERE l.project_id = p.id
        )
        ORDER BY p.id
        "#,
    )?;
    let candidates = stmt
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);

    let mut known = conn.prepare("SELECT EXISTS(SELECT 1 FROM glossaries WHERE id = ?1)")?;
    let mut plan = Vec::new();
    for (project_id, settings) in candidates {
        let Some(settings) = settings else { continue };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&settings) else {
            // A settings blob that is not JSON is somebody else's problem; it
            // is not this step's business to reject a database over it.
            continue;
        };
        let Some(ids) = value.get("glossary_ids").and_then(serde_json::Value::as_array) else {
            continue;
        };
        let mut adopted: Vec<String> = Vec::new();
        for id in ids {
            let Some(id) = id.as_str() else { continue };
            if adopted.iter().any(|seen| seen == id) {
                continue;
            }
            let exists: bool = known.query_row([id], |row| row.get(0))?;
            if !exists {
                // A glossary the settings name but the database does not have
                // cannot be linked: the foreign key would refuse it, and a
                // dangling id is not a relationship.
                eprintln!(
                    "Glossary link adoption: project {project_id} names glossary {id}, which does not exist; skipping it"
                );
                continue;
            }
            adopted.push(id.to_string());
        }
        if !adopted.is_empty() {
            plan.push((project_id, adopted));
        }
    }
    Ok(plan)
}

/// Read-only: is there a project whose glossaries are recorded only in its
/// settings blob? Folded into [`requires_compatibility_mutation`] so a
/// file-backed database is snapshotted before adoption writes to it.
pub fn requires_glossary_link_adoption(conn: &Connection) -> MigrationResult<bool> {
    Ok(!plan_glossary_link_adoption(conn)?.is_empty())
}

/// Adopt every project's `settings.glossary_ids` into
/// `project_glossary_links`, in array order, `priority` ascending from 0.
///
/// Returns the number of link rows written. Idempotent: a second call finds
/// every project already linked and writes nothing.
pub fn adopt_settings_glossary_links(conn: &Connection) -> MigrationResult<usize> {
    let plan = plan_glossary_link_adoption(conn)?;
    if plan.is_empty() {
        return Ok(0);
    }
    let mut insert = conn.prepare(
        "INSERT OR IGNORE INTO project_glossary_links (project_id, glossary_id, priority)
         VALUES (?1, ?2, ?3)",
    )?;
    let mut written = 0usize;
    for (project_id, glossary_ids) in &plan {
        for (priority, glossary_id) in glossary_ids.iter().enumerate() {
            written += insert.execute(rusqlite::params![project_id, glossary_id, priority as i64])?;
        }
    }
    eprintln!(
        "Glossary link adoption: adopted {written} glossary link(s) across {} project(s) from settings.glossary_ids",
        plan.len()
    );
    Ok(written)
}

/// Read-only: does `project_files` still lack its parser metadata column?
pub fn requires_parser_metadata_column(conn: &Connection) -> MigrationResult<bool> {
    Ok(table_exists(conn, "project_files")? && !column_exists(conn, "project_files", "metadata")?)
}

// ============================================================================
// Schema convergence
// ============================================================================

/// A declared column that `ALTER TABLE … ADD COLUMN` cannot put back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnconvergeableColumn {
    pub table: String,
    pub column: String,
    pub reason: &'static str,
}

/// What convergence did (or, from `schema_divergence`, would do).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConvergenceReport {
    pub created_tables: Vec<String>,
    pub added_columns: Vec<(String, String)>,
    pub created_indexes: Vec<String>,
    pub created_triggers: Vec<String>,
    /// Declared columns a live table lacks that SQLite cannot add. They are
    /// reported by name on stderr and here, never silently skipped; putting
    /// one back is a table rebuild, which is a one-off script, not startup.
    pub unconvergeable_columns: Vec<UnconvergeableColumn>,
}

impl ConvergenceReport {
    /// Whether applying the plan writes anything.
    pub fn requires_mutation(&self) -> bool {
        !self.created_tables.is_empty()
            || !self.added_columns.is_empty()
            || !self.created_indexes.is_empty()
            || !self.created_triggers.is_empty()
    }

    /// Whether this open added `table.column`, as opposed to finding it.
    pub fn added(&self, table: &str, column: &str) -> bool {
        self.added_columns
            .iter()
            .any(|(t, c)| t.eq_ignore_ascii_case(table) && c.eq_ignore_ascii_case(column))
    }
}

fn declared() -> MigrationResult<&'static DeclaredSchema> {
    declared_schema().map_err(MigrationError::Convergence)
}

/// The `SCHEMA_SQL` text for a declared object, used both to create it and as
/// the exact definition validation compares a live object against.
fn declared_sql(kind: &str, name: &str) -> MigrationResult<&'static str> {
    let schema = declared()?;
    let statement = match kind {
        "table" => schema.table(name),
        "index" => schema.index(name),
        "trigger" => schema.trigger(name),
        _ => None,
    };
    statement.map(|s| s.sql.as_str()).ok_or_else(|| {
        MigrationError::Convergence(format!("SCHEMA_SQL declares no {kind} named {name}"))
    })
}

/// Bring the live database to `SCHEMA_SQL` inside the caller's transaction.
///
/// Order matters: tables (so `ADD COLUMN … REFERENCES` and index targets
/// exist), then columns, then indexes and triggers, some of which name the
/// columns just added. Every statement is `IF NOT EXISTS`, so a database that
/// already matches is untouched.
pub fn converge_schema(conn: &Connection) -> MigrationResult<ConvergenceReport> {
    apply_convergence(conn, true)
}

/// Read-only: what `converge_schema` would do.
pub fn schema_divergence(conn: &Connection) -> MigrationResult<ConvergenceReport> {
    apply_convergence(conn, false)
}

/// Convenience for callers outside a migration: converge in one transaction.
pub fn converge(conn: &mut Connection) -> MigrationResult<ConvergenceReport> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let report = converge_schema(&tx)?;
    tx.commit()?;
    Ok(report)
}

fn apply_convergence(conn: &Connection, execute: bool) -> MigrationResult<ConvergenceReport> {
    let schema = declared()?;
    let mut report = ConvergenceReport::default();

    // Phase 1: tables and the seed row.
    for statement in &schema.statements {
        match &statement.object {
            DeclaredObject::Table { name, .. } | DeclaredObject::VirtualTable { name } => {
                if !table_exists(conn, name)? {
                    if execute {
                        conn.execute_batch(&statement.sql)?;
                    }
                    report.created_tables.push(name.clone());
                }
            }
            DeclaredObject::Insert => {
                if execute {
                    conn.execute_batch(&statement.sql)?;
                }
            }
            _ => {}
        }
    }

    // Phase 2: every declared column a pre-existing table lacks.
    for (table, columns, _) in schema.tables() {
        if report.created_tables.iter().any(|t| t == table) {
            continue;
        }
        let live = live_columns(conn, table)?;
        for column in columns {
            if live.iter().any(|c| c.eq_ignore_ascii_case(&column.name)) {
                continue;
            }
            match column.unaddable {
                None => {
                    if execute {
                        conn.execute_batch(&format!(
                            "ALTER TABLE {} ADD COLUMN {}",
                            quote_identifier(table)?,
                            column.definition
                        ))
                        .map_err(|e| {
                            MigrationError::Convergence(format!(
                                "adding {table}.{} as declared ({}): {e}",
                                column.name, column.definition
                            ))
                        })?;
                    }
                    report
                        .added_columns
                        .push((table.to_string(), column.name.clone()));
                }
                Some(reason) => report.unconvergeable_columns.push(UnconvergeableColumn {
                    table: table.to_string(),
                    column: column.name.clone(),
                    reason,
                }),
            }
        }
    }

    // Phase 3: indexes and triggers, now that their columns exist.
    //
    // Two lineage rules. An abandoned development lineage shipped a table
    // named `segment_revisions` that keys off a character card and carries a
    // body column; `CREATE TABLE IF NOT EXISTS` rightly leaves it alone, so
    // its indexes are created only once `segment_id` is present rather than
    // failing on columns that are not there. And a trigger over a table that
    // still lacks a declared column is deferred to the data step that owns
    // it: a trigger resolves columns when it fires, and one created now would
    // refuse every write to that table. Any other index over a missing column
    // fails, and names it.
    let abandoned_segment_revisions = !column_exists(conn, "segment_revisions", "segment_id")?;
    for statement in &schema.statements {
        let (kind, name, table, list) = match &statement.object {
            DeclaredObject::Index { name, table } => ("index", name, table, &mut report.created_indexes),
            DeclaredObject::Trigger { name, table } => ("trigger", name, table, &mut report.created_triggers),
            _ => continue,
        };
        if kind == "index" && abandoned_segment_revisions && table.eq_ignore_ascii_case("segment_revisions") {
            continue;
        }
        if kind == "trigger"
            && report
                .unconvergeable_columns
                .iter()
                .any(|c| c.table.eq_ignore_ascii_case(table))
        {
            continue;
        }
        if !schema_object_exists(conn, kind, name)? {
            if execute {
                conn.execute_batch(&statement.sql)?;
            }
            list.push(name.clone());
        }
    }

    if execute {
        if report.requires_mutation() {
            eprintln!(
                "Schema convergence: created tables {:?}, added columns {:?}, created indexes {:?}, created triggers {:?}",
                report.created_tables,
                report.added_columns,
                report.created_indexes,
                report.created_triggers
            );
        }
        for column in &report.unconvergeable_columns {
            eprintln!(
                "Schema convergence: {}.{} is declared but missing and cannot be added ({}); it needs a one-off table rebuild",
                column.table, column.column, column.reason
            );
        }
    }
    Ok(report)
}

fn live_columns(conn: &Connection, table: &str) -> MigrationResult<Vec<String>> {
    let mut stmt = conn.prepare("SELECT name FROM pragma_table_info(?1)")?;
    let columns = stmt
        .query_map([table], |row| row.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(columns)
}

/// Add one declared column to a live table, or explain why it cannot be.
/// Used by a data step that runs outside the open path (a direct migration
/// call) and needs its column before it can backfill.
fn add_declared_column(conn: &Connection, table: &str, column: &str) -> MigrationResult<()> {
    let declared = declared()?
        .column(table, column)
        .ok_or_else(|| MigrationError::Convergence(format!("SCHEMA_SQL declares no column {table}.{column}")))?;
    if let Some(reason) = declared.unaddable {
        return Err(MigrationError::Convergence(format!(
            "{table}.{column} is missing and cannot be added ({reason})"
        )));
    }
    conn.execute_batch(&format!(
        "ALTER TABLE {} ADD COLUMN {}",
        quote_identifier(table)?,
        declared.definition
    ))?;
    Ok(())
}

/// Repair character-card tables from pre-project-card builds. This is kept
/// independent of schema_version because some affected databases recorded v3.
pub fn repair_legacy_character_cards(conn: &mut Connection) -> MigrationResult<()> {
    let plan = classify_legacy_character_card_repair(conn)?;
    let Some(layout) = plan.layout else {
        return Ok(());
    };

    if layout == CharacterCardLayout::Current {
        // Relation reconstruction and version normalization are deliberately
        // one transaction.  In particular, a trigger or other late failure
        // while inserting the normalized version must roll back the newly
        // created relation and its copied rows as well.
        if plan.has_legacy_relation && !plan.has_current_relation {
            let tx = conn.transaction()?;
            tx.execute_batch(declared_sql("table", "project_character_cards")?)?;
            tx.execute_batch(declared_sql("index", "idx_project_character_cards_card")?)?;
            tx.execute_batch(
                "INSERT INTO project_character_cards SELECT project_id, character_card_id FROM project_character_cards_legacy;",
            )?;
            if LEGACY_CARD_LINEAGE_VERSIONS.contains(&plan.version) {
                normalize_schema_version(&tx)?;
            }
            tx.commit()?;
        } else if LEGACY_CARD_LINEAGE_VERSIONS.contains(&plan.version) {
            let tx = conn.transaction()?;
            normalize_schema_version(&tx)?;
            tx.commit()?;
        }
        return Ok(());
    }
    let tx = conn.transaction()?;
    if !table_exists(&tx, "projects")? {
        return Err(MigrationError::MigrationFailed(
            3,
            "Cannot map legacy character cards: projects table is missing".into(),
        ));
    }
    if !table_exists(&tx, "project_character_cards")? {
        return Err(MigrationError::MigrationFailed(
            3,
            "Cannot map legacy character cards: project_character_cards is missing".into(),
        ));
    }
    let has_voice_profile = column_exists(&tx, "character_cards", "voice_profile")?;
    let has_created = column_exists(&tx, "character_cards", "created_at")?;
    let has_updated = column_exists(&tx, "character_cards", "updated_at")?;
    let has_modified = column_exists(&tx, "character_cards", "modified_at")?;
    let has_data = column_exists(&tx, "character_cards", "data")?;
    let has_unassigned_cards: bool = tx.query_row(
        "SELECT EXISTS(
            SELECT 1 FROM character_cards c
            WHERE NOT EXISTS (
                SELECT 1 FROM project_character_cards pcc
                WHERE pcc.character_card_id = c.id
            )
        )",
        [],
        |row| row.get(0),
    )?;
    if has_unassigned_cards {
        ensure_orphan_project(&tx)?;
    }
    let data_expr = if has_data && has_voice_profile {
        "json_set(c.data, '$.voice_profile', c.voice_profile)".to_string()
    } else if has_data {
        "c.data".to_string()
    } else if has_voice_profile {
        "json_object('name', c.name, 'description', c.voice_profile, 'voice_profile', c.voice_profile)".to_string()
    } else {
        return Err(MigrationError::MigrationFailed(
            3,
            "Cannot preserve legacy character card: no data or voice_profile column".into(),
        ));
    };
    tx.execute_batch("ALTER TABLE character_cards RENAME TO character_cards_legacy;")?;
    // Keep the historical many-to-many graph intact as an archive; the
    // current card contract has one canonical project_id, while all original
    // associations remain queryable for later per-project linking.
    tx.execute_batch(
        "ALTER TABLE project_character_cards RENAME TO project_character_cards_legacy;",
    )?;
    // The current card tables, straight from SCHEMA_SQL. The relation table is
    // created below once the cards it references exist.
    // Schema 11's card table references the narrative characters and their
    // phases; with foreign keys on, SQLite refuses a write to a child table
    // whose parent table is missing, so those come first.
    for table in ["characters", "character_phases", "character_cards", "character_card_revisions", "rework_requests"] {
        tx.execute_batch(declared_sql("table", table)?)?;
    }
    for index in ["idx_cards_project", "idx_rework_project", "idx_rework_open"] {
        tx.execute_batch(declared_sql("index", index)?)?;
    }
    let project_expr = if has_unassigned_cards {
        "COALESCE((SELECT pcc.project_id FROM project_character_cards_legacy pcc WHERE pcc.character_card_id = c.id ORDER BY pcc.project_id LIMIT 1), '00000000-0000-0000-0000-000000000001')"
    } else {
        "(SELECT pcc.project_id FROM project_character_cards_legacy pcc WHERE pcc.character_card_id = c.id ORDER BY pcc.project_id LIMIT 1)"
    };
    let created_expr = if has_created {
        "c.created_at"
    } else {
        "strftime('%Y-%m-%dT%H:%M:%SZ','now')"
    };
    let modified_expr = if has_updated {
        "c.updated_at"
    } else if has_modified {
        "c.modified_at"
    } else {
        "strftime('%Y-%m-%dT%H:%M:%SZ','now')"
    };
    tx.execute_batch(&format!(
        "INSERT INTO character_cards (id, project_id, name, data, avatar_path, revision, created_at, modified_at)
         SELECT c.id, {project_expr}, c.name, {data_expr}, NULL, 1,
                {created_expr}, {modified_expr}
         FROM character_cards_legacy c;"
    ))?;
    tx.execute_batch(declared_sql("table", "project_character_cards")?)?;
    tx.execute_batch(declared_sql("index", "idx_project_character_cards_card")?)?;
    tx.execute_batch(
        "INSERT INTO project_character_cards (project_id, character_card_id)
      SELECT project_id, character_card_id FROM project_character_cards_legacy;
    INSERT OR IGNORE INTO project_character_cards (project_id, character_card_id)
      SELECT '00000000-0000-0000-0000-000000000001', c.id
      FROM character_cards c
      WHERE c.project_id = '00000000-0000-0000-0000-000000000001';",
    )?;
    if LEGACY_CARD_LINEAGE_VERSIONS.contains(&plan.version) {
        normalize_schema_version(&tx)?;
    }
    tx.commit()?;
    Ok(())
}

/// Read-only classification used at every file-backed mutation boundary.
///
/// A schema version alone cannot identify a legacy character-card database:
/// some pre-project-card databases recorded version 3 even though startup
/// must rebuild their character tables. Keep this classifier side-effect free
/// so callers can decide whether to snapshot before opening a writable pool.
pub fn requires_legacy_character_card_repair(conn: &Connection) -> MigrationResult<bool> {
    Ok(classify_legacy_character_card_repair(conn)?.requires_mutation())
}

#[derive(Debug, Clone, Copy)]
struct CharacterCardRepairPlan {
    version: i32,
    layout: Option<CharacterCardLayout>,
    has_legacy_relation: bool,
    has_current_relation: bool,
}

impl CharacterCardRepairPlan {
    fn requires_mutation(self) -> bool {
        match self.layout {
            None => false,
            Some(CharacterCardLayout::Legacy) => true,
            Some(CharacterCardLayout::Current) => {
                (self.has_legacy_relation && !self.has_current_relation)
                    || LEGACY_CARD_LINEAGE_VERSIONS.contains(&self.version)
            }
        }
    }
}

/// Schema versions recorded by abandoned character-card development lineages.
///
/// A database claiming one of these cannot be trusted to have the shape its
/// version implies, so its character-card layout is verified against known
/// lineages before any repair runs. Versions outside this range are ordinary
/// rungs of the ladder and get no such treatment.
const LEGACY_CARD_LINEAGE_VERSIONS: std::ops::RangeInclusive<i32> = 4..=5;

fn classify_legacy_character_card_repair(
    conn: &Connection,
) -> MigrationResult<CharacterCardRepairPlan> {
    let version = get_version(conn)?;
    if version > SCHEMA_VERSION {
        return Err(MigrationError::CannotDowngrade(version, SCHEMA_VERSION));
    }

    // Versions 4 and 5 came from multiple development lineages. Do not infer
    // a lineage from a few familiar column names: opening a malformed database
    // must not allow SCHEMA_SQL or a version rewrite to destroy data. The
    // classifier is read-only and checks the complete table_xinfo/FK shape
    // before any repair transaction starts.
    let admitted_layout = if LEGACY_CARD_LINEAGE_VERSIONS.contains(&version) {
        Some(known_legacy_character_schema(conn)?.ok_or_else(|| {
            MigrationError::MigrationFailed(
                version,
                "schema version does not match known character-card lineage".into(),
            )
        })?)
    } else {
        None
    };

    if !table_exists(conn, "character_cards")? {
        return Ok(CharacterCardRepairPlan {
            version,
            layout: None,
            has_legacy_relation: false,
            has_current_relation: false,
        });
    }

    let current_layout = matches!(admitted_layout, Some(CharacterCardLayout::Current))
        || (admitted_layout.is_none()
            && column_exists(conn, "character_cards", "project_id")?
            && column_exists(conn, "character_cards", "avatar_path")?
            && column_exists(conn, "character_cards", "revision")?
            && column_exists(conn, "character_cards", "created_at")?
            && column_exists(conn, "character_cards", "modified_at")?);

    Ok(CharacterCardRepairPlan {
        version,
        layout: Some(if current_layout {
            CharacterCardLayout::Current
        } else {
            CharacterCardLayout::Legacy
        }),
        has_legacy_relation: table_exists(conn, "project_character_cards_legacy")?,
        has_current_relation: table_exists(conn, "project_character_cards")?,
    })
}

/// Settle a repaired legacy database on the top of the burned lineage.
///
/// It must be the lineage ceiling and not `SCHEMA_VERSION`: repair establishes
/// the character-card shape and nothing else, so stamping the ladder's current
/// top would claim every later migration had run and the loop in
/// `migrate_transaction` would then skip them. While the ladder ended at the
/// lineage the two were the same number and the distinction did not show.
fn normalize_schema_version(conn: &Connection) -> MigrationResult<()> {
    let lineage_top = *LEGACY_CARD_LINEAGE_VERSIONS.end();
    conn.execute(
        "DELETE FROM schema_version WHERE version > ?",
        [SCHEMA_VERSION],
    )?;
    conn.execute(
        "INSERT OR IGNORE INTO schema_version (version) VALUES (?)",
        [lineage_top],
    )?;
    Ok(())
}

/// The dispatch ledger objects migration 9 publishes and every later open
/// validates against their `SCHEMA_SQL` declarations, `(kind, name)`.
const DISPATCH_LEDGER_OBJECTS: [(&str, &str); 4] = [
    ("table", "operation_dispatches"),
    ("table", "operation_dispatch_legacy"),
    ("table", "operation_dispatch_meta"),
    ("index", "idx_operation_dispatches_recovery"),
];

const KNOWN_BATCH_OPERATION_KINDS: [&str; 3] = [
    "edit_segment_batch",
    "edit_segment_grid_batch",
    "undo_segment_batch",
];

#[derive(Debug, Clone, Copy, Default)]
struct DispatchLedgerCompatibilityPlan {
    create_dispatches: bool,
    create_legacy: bool,
    create_recovery_index: bool,
}

impl DispatchLedgerCompatibilityPlan {
    fn requires_mutation(self) -> bool {
        self.create_dispatches || self.create_legacy || self.create_recovery_index
    }
}

fn dispatch_migration_error(message: impl Into<String>) -> MigrationError {
    MigrationError::MigrationFailed(9, message.into())
}

fn schema_object_exists(conn: &Connection, object_type: &str, name: &str) -> MigrationResult<bool> {
    let count: i32 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = ?1 AND name = ?2",
        [object_type, name],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

fn normalized_create_definition(sql: &str, object_type: &str) -> String {
    let mut normalized = normalize_schema_token(sql);
    while normalized.ends_with(';') {
        normalized.pop();
    }
    let optional = format!("create{object_type}ifnotexists");
    let required = format!("create{object_type}");
    if let Some(rest) = normalized.strip_prefix(&optional) {
        format!("{required}{rest}")
    } else {
        normalized
    }
}

fn exact_schema_object_definition(
    conn: &Connection,
    object_type: &str,
    name: &str,
    expected: &str,
) -> MigrationResult<bool> {
    let actual: Option<String> = conn
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = ?1 AND name = ?2",
            [object_type, name],
            |row| row.get(0),
        )
        .optional()?;
    Ok(actual.is_some_and(|actual| {
        normalized_create_definition(&actual, object_type)
            == normalized_create_definition(expected, object_type)
    }))
}

/// Whether the declared dispatch-ledger object exists; an object that exists
/// with any other definition is refused.
fn validate_existing_dispatch_object(
    conn: &Connection,
    object_type: &str,
    name: &str,
) -> MigrationResult<bool> {
    let expected = declared_sql(object_type, name)?;
    let exists = schema_object_exists(conn, object_type, name)?;
    if exists && !exact_schema_object_definition(conn, object_type, name, expected)? {
        return Err(dispatch_migration_error(format!(
            "{name} has an incompatible schema; restore from backup or repair it explicitly"
        )));
    }
    Ok(exists)
}

fn row_count(conn: &Connection, table: &str) -> MigrationResult<i64> {
    Ok(conn.query_row(
        &format!("SELECT COUNT(*) FROM {}", quote_identifier(table)?),
        [],
        |row| row.get(0),
    )?)
}

fn validate_dispatch_ledger_data(
    conn: &Connection,
    has_dispatches: bool,
    has_legacy: bool,
) -> MigrationResult<()> {
    if !table_exists(conn, "operations")? || !table_exists(conn, "projects")? {
        return Err(dispatch_migration_error(
            "schema 9 requires the operations and projects tables",
        ));
    }

    if has_dispatches {
        // The supported pairs are exactly the three batch kinds at schema 1
        // or 2. A known kind at any other schema was written by a build this
        // one does not know; refuse to open rather than guess at it. Unknown
        // kinds keep the existing opaque, non-auto-replay admission.
        let unsupported_known_schema: bool = conn.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM operation_dispatches d
                WHERE d.kind IN ('edit_segment_batch', 'edit_segment_grid_batch', 'undo_segment_batch')
                  AND d.request_schema NOT IN (1, 2)
            )",
            [],
            |row| row.get(0),
        )?;
        if unsupported_known_schema {
            return Err(dispatch_migration_error(
                "known batch dispatch uses an unsupported request schema; only schema 1 and 2 are admitted",
            ));
        }
        let invalid_known_json: bool = conn.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM operation_dispatches d
                WHERE ((d.kind = 'edit_segment_batch' AND d.request_schema IN (1, 2))
                    OR (d.kind = 'edit_segment_grid_batch' AND d.request_schema IN (1, 2))
                    OR (d.kind = 'undo_segment_batch' AND d.request_schema IN (1, 2)))
                  AND (json_valid(d.request_json) = 0
                       OR json_type(d.request_json, '$') IS NOT 'object')
            )",
            [],
            |row| row.get(0),
        )?;
        if invalid_known_json {
            return Err(dispatch_migration_error(
                "known batch dispatch request JSON is malformed or not an object",
            ));
        }
        let invalid_known_identity: bool = conn.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM operation_dispatches d
                WHERE ((d.kind = 'edit_segment_batch' AND d.request_schema IN (1, 2))
                    OR (d.kind = 'edit_segment_grid_batch' AND d.request_schema IN (1, 2))
                    OR (d.kind = 'undo_segment_batch' AND d.request_schema IN (1, 2)))
                  AND (json_type(d.request_json, '$.project_id') IS NOT 'text'
                       OR json_extract(d.request_json, '$.project_id') <> d.project_id
                       OR json_type(d.request_json, '$.actor_id') IS NOT 'text'
                       OR json_extract(d.request_json, '$.actor_id') <> d.actor_id
                       OR json_type(d.request_json, '$.kind') IS NOT 'text'
                       OR json_extract(d.request_json, '$.kind') <> d.kind
                       OR json_type(d.request_json, '$.request_schema') IS NOT 'integer'
                       OR json_extract(d.request_json, '$.request_schema') <> d.request_schema)
            )",
            [],
            |row| row.get(0),
        )?;
        if invalid_known_identity {
            return Err(dispatch_migration_error(
                "known batch dispatch columns disagree with canonical request identity",
            ));
        }
        let mut statement = conn.prepare(
            "SELECT request_json, request_sha256 FROM operation_dispatches d
             WHERE (d.kind = 'edit_segment_batch' AND d.request_schema IN (1, 2))
                OR (d.kind = 'edit_segment_grid_batch' AND d.request_schema IN (1, 2))
                OR (d.kind = 'undo_segment_batch' AND d.request_schema IN (1, 2))",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (request_json, request_sha256) = row?;
            if request_sha256 != hex::encode(Sha256::digest(request_json.as_bytes())) {
                return Err(dispatch_migration_error(
                    "known batch dispatch request checksum is invalid",
                ));
            }
        }

        let contradictory: bool = conn.query_row(
            "SELECT EXISTS(
                SELECT 1
                FROM operation_dispatches d
                LEFT JOIN operations o ON o.id = d.operation_id
                LEFT JOIN projects p ON p.id = d.project_id
                WHERE p.id IS NULL
                   OR d.request_schema <= 0
                   OR (d.state = 'pending' AND
                       (d.completed_at IS NOT NULL OR d.acknowledged_at IS NOT NULL OR o.id IS NOT NULL))
                   OR (d.state = 'completed' AND
                       (d.completed_at IS NULL OR o.id IS NULL
                        OR o.kind <> d.kind
                        OR o.actor_id <> d.actor_id
                        OR o.request_schema <> d.request_schema
                        OR o.request_sha256 <> d.request_sha256
                        OR o.request_json <> d.request_json))
                   OR d.state NOT IN ('pending', 'completed')
            )",
            [],
            |row| row.get(0),
        )?;
        if contradictory {
            return Err(dispatch_migration_error(
                "operation dispatch rows contradict terminal operation or timestamp provenance",
            ));
        }
    }

    if has_legacy {
        let orphaned: bool = conn.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM operation_dispatch_legacy l
                LEFT JOIN operations o ON o.id = l.operation_id
                WHERE o.id IS NULL
            )",
            [],
            |row| row.get(0),
        )?;
        if orphaned {
            return Err(dispatch_migration_error(
                "operation_dispatch_legacy contains an unknown operation id",
            ));
        }
    }

    if has_dispatches && has_legacy {
        let overlap: bool = conn.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM operation_dispatch_legacy l
                JOIN operation_dispatches d ON d.operation_id = l.operation_id
            )",
            [],
            |row| row.get(0),
        )?;
        if overlap {
            return Err(dispatch_migration_error(
                "an operation cannot be both dispatched and pre-v9 legacy",
            ));
        }
    }

    // A known batch operation is provenanced by its dispatch row, by pre-v9
    // legacy membership, or by an operation_project_provenance decision.
    // The third is what lets `delete_project` retain operation bytes after
    // the dispatch row cascades (archive contract, root decision M1).
    let has_provenance = table_exists(conn, "operation_project_provenance")?;
    let mut sql =
        String::from("SELECT EXISTS(SELECT 1 FROM operations o WHERE o.kind IN (?1, ?2, ?3)");
    if has_dispatches {
        sql.push_str(
            " AND NOT EXISTS (SELECT 1 FROM operation_dispatches d WHERE d.operation_id = o.id)",
        );
    }
    if has_legacy {
        sql.push_str(
            " AND NOT EXISTS (SELECT 1 FROM operation_dispatch_legacy l WHERE l.operation_id = o.id)",
        );
    }
    if has_provenance {
        sql.push_str(
            " AND NOT EXISTS (SELECT 1 FROM operation_project_provenance p WHERE p.operation_id = o.id)",
        );
    }
    sql.push_str(")");
    let unmarked_known_batch: bool =
        conn.query_row(&sql, KNOWN_BATCH_OPERATION_KINDS, |row| row.get(0))?;
    if unmarked_known_batch {
        return Err(dispatch_migration_error(
            "a known batch operation has neither a dispatch row nor pre-v9 provenance nor a project provenance decision",
        ));
    }

    Ok(())
}

fn classify_dispatch_ledger_compatibility(
    conn: &Connection,
) -> MigrationResult<DispatchLedgerCompatibilityPlan> {
    let meta_exists = validate_existing_dispatch_object(conn, "table", "operation_dispatch_meta")?;
    if !meta_exists {
        return Err(dispatch_migration_error(
            "schema 9 is missing operation dispatch installation provenance; automatic repair is unsafe",
        ));
    }
    let markers = conn
        .prepare("SELECT singleton, installed_schema FROM operation_dispatch_meta")?
        .query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    if markers.as_slice() != [(1, 9)] {
        return Err(dispatch_migration_error(
            "schema 9 has missing, duplicate, or invalid operation dispatch installation provenance",
        ));
    }

    let dispatches_exist =
        validate_existing_dispatch_object(conn, "table", "operation_dispatches")?;
    let legacy_exists =
        validate_existing_dispatch_object(conn, "table", "operation_dispatch_legacy")?;
    let recovery_index_exists =
        validate_existing_dispatch_object(conn, "index", "idx_operation_dispatches_recovery")?;
    if recovery_index_exists && !dispatches_exist {
        return Err(dispatch_migration_error(
            "operation dispatch recovery index exists without its table",
        ));
    }

    let operation_count = if table_exists(conn, "operations")? {
        row_count(conn, "operations")?
    } else {
        return Err(dispatch_migration_error(
            "schema 9 is missing the operations table",
        ));
    };
    if !legacy_exists && operation_count != 0 {
        return Err(dispatch_migration_error(
            "operation_dispatch_legacy is missing beside existing operations; provenance cannot be recovered",
        ));
    }

    validate_dispatch_ledger_data(conn, dispatches_exist, legacy_exists)?;

    Ok(DispatchLedgerCompatibilityPlan {
        create_dispatches: !dispatches_exist,
        create_legacy: !legacy_exists,
        create_recovery_index: !recovery_index_exists,
    })
}

fn require_complete_dispatch_ledger(conn: &Connection) -> MigrationResult<()> {
    let plan = classify_dispatch_ledger_compatibility(conn)?;
    if plan.requires_mutation() {
        return Err(dispatch_migration_error(
            "current database is missing required operation dispatch objects",
        ));
    }
    Ok(())
}

/// Migration 9's data step: publish the installation singleton and classify
/// every pre-v9 operation as legacy provenance. The ledger objects themselves
/// come from `SCHEMA_SQL` via convergence, which has already run; here they
/// must exist, match their declarations exactly, and be empty.
fn install_dispatch_ledger(conn: &Connection) -> MigrationResult<()> {
    for (kind, name) in DISPATCH_LEDGER_OBJECTS {
        if !validate_existing_dispatch_object(conn, kind, name)? {
            return Err(dispatch_migration_error(format!(
                "schema 9 requires {name}, which convergence did not create"
            )));
        }
    }
    for table in [
        "operation_dispatches",
        "operation_dispatch_legacy",
        "operation_dispatch_meta",
    ] {
        if row_count(conn, table)? != 0 {
            return Err(dispatch_migration_error(format!(
                "pre-v9 database contains unexpected {table} data"
            )));
        }
    }

    conn.execute(
        "INSERT INTO operation_dispatch_legacy(operation_id) SELECT id FROM operations",
        [],
    )?;
    conn.execute(
        "INSERT INTO operation_dispatch_meta(singleton, installed_schema) VALUES (1, 9)",
        [],
    )?;
    validate_dispatch_ledger_data(conn, true, true)
}

const TARGET_PRESENCE_COLUMNS: [(&str, &str, &str); 3] = [
    ("segments", "target", "target_present"),
    ("segment_revisions", "target_text", "target_present"),
    ("edit_drafts", "latest_target", "latest_target_present"),
];

/// The presence triggers, declared in `SCHEMA_SQL`; migration 10 and every
/// later open check the live ones against those declarations exactly.
const TARGET_PRESENCE_TRIGGERS: [&str; 6] = [
    "validate_segments_target_presence_insert",
    "validate_segments_target_presence_update",
    "validate_segment_revisions_target_presence_insert",
    "validate_segment_revisions_target_presence_update",
    "validate_edit_drafts_target_presence_insert",
    "validate_edit_drafts_target_presence_update",
];

fn presence_migration_error(message: impl Into<String>) -> MigrationError {
    MigrationError::MigrationFailed(10, message.into())
}

fn validate_presence_column_shape(
    conn: &Connection,
    table: &str,
    column: &str,
) -> MigrationResult<bool> {
    if !table_exists(conn, table)? {
        return Err(presence_migration_error(format!(
            "target presence table {table} is missing"
        )));
    }
    let actual: Option<(String, bool, Option<String>, i32, i32)> = conn
        .query_row(
            "SELECT type, \"notnull\", dflt_value, pk, hidden
             FROM pragma_table_xinfo(?1) WHERE name = ?2",
            [table, column],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get::<_, i32>(1)? != 0,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        )
        .optional()?;
    let Some((data_type, not_null, default, primary_key, hidden)) = actual else {
        return Ok(false);
    };
    let expected_fragment = format!("{column}integernotnulldefault0check({column}in(0,1))");
    let table_sql: String = conn.query_row(
        "SELECT sql FROM sqlite_master WHERE type='table' AND name=?1",
        [table],
        |row| row.get(0),
    )?;
    let normalized_table_sql = normalize_schema_token(&table_sql);
    let exact_declaration = [
        format!("({expected_fragment},"),
        format!(",{expected_fragment},"),
        format!(",{expected_fragment})"),
        format!("({expected_fragment})"),
    ]
    .iter()
    .any(|candidate| normalized_table_sql.contains(candidate));
    if normalize_schema_token(&data_type) != "integer"
        || !not_null
        || normalize_optional_schema_token(default.as_deref()) != Some("0".into())
        || primary_key != 0
        || hidden != 0
        || !exact_declaration
    {
        return Err(presence_migration_error(format!(
            "{table}.{column} has an incompatible schema"
        )));
    }
    Ok(true)
}

fn validate_presence_rows(
    conn: &Connection,
    table: &str,
    text_column: &str,
    presence_column: &str,
) -> MigrationResult<()> {
    let sql = format!(
        "SELECT EXISTS(SELECT 1 FROM {} WHERE typeof({}) <> 'text'
           OR typeof({}) <> 'integer' OR {} NOT IN (0,1)
           OR ({} = 0 AND {} <> ''))",
        quote_identifier(table)?,
        quote_identifier(text_column)?,
        quote_identifier(presence_column)?,
        quote_identifier(presence_column)?,
        quote_identifier(presence_column)?,
        quote_identifier(text_column)?,
    );
    let invalid: bool = conn.query_row(&sql, [], |row| row.get(0))?;
    if invalid {
        return Err(presence_migration_error(format!(
            "{table} contains invalid target presence data"
        )));
    }
    Ok(())
}

/// Every presence object that is present must have its declared shape; a
/// missing one is left for convergence to put back. Read-only.
fn validate_target_presence_shapes(conn: &Connection) -> MigrationResult<()> {
    for (table, _, presence_column) in TARGET_PRESENCE_COLUMNS {
        if table_exists(conn, table)? {
            validate_presence_column_shape(conn, table, presence_column)?;
        }
    }
    for name in TARGET_PRESENCE_TRIGGERS {
        if schema_object_exists(conn, "trigger", name)?
            && !exact_schema_object_definition(conn, "trigger", name, declared_sql("trigger", name)?)?
        {
            return Err(presence_migration_error(format!(
                "current database is missing or has an incompatible {name} trigger"
            )));
        }
    }
    Ok(())
}

fn validate_target_presence_objects(conn: &Connection) -> MigrationResult<()> {
    for (table, text_column, presence_column) in TARGET_PRESENCE_COLUMNS {
        if !validate_presence_column_shape(conn, table, presence_column)? {
            return Err(presence_migration_error(format!(
                "current database is missing {table}.{presence_column}"
            )));
        }
        validate_presence_rows(conn, table, text_column, presence_column)?;
    }
    for name in TARGET_PRESENCE_TRIGGERS {
        if !exact_schema_object_definition(conn, "trigger", name, declared_sql("trigger", name)?)? {
            return Err(presence_migration_error(format!(
                "current database is missing or has an incompatible {name} trigger"
            )));
        }
    }
    Ok(())
}

/// Rows whose text column is not text cannot be given a presence value; they
/// are refused before any backfill touches the table (the presence triggers
/// would otherwise refuse the same rows with a less specific message).
fn validate_presence_text_type(
    conn: &Connection,
    table: &str,
    text_column: &str,
) -> MigrationResult<()> {
    let sql = format!(
        "SELECT EXISTS(SELECT 1 FROM {} WHERE typeof({}) <> 'text')",
        quote_identifier(table)?,
        quote_identifier(text_column)?,
    );
    let invalid: bool = conn.query_row(&sql, [], |row| row.get(0))?;
    if invalid {
        return Err(presence_migration_error(format!(
            "{table} contains invalid target presence data"
        )));
    }
    Ok(())
}

/// Migration 10's data step. The columns and triggers are declared in
/// `SCHEMA_SQL`; convergence has normally put them in place before this runs
/// and `converged` says which columns it added. A column that convergence
/// added (or that is still missing, when this is called directly) is
/// backfilled from its text column; a column that was already there must
/// have the declared shape and valid rows, and is not rewritten. A trigger
/// that exists with any other definition is refused.
fn install_target_presence(conn: &Connection, converged: &ConvergenceReport) -> MigrationResult<()> {
    let mut newly_added = Vec::new();
    for (table, text_column, presence_column) in TARGET_PRESENCE_COLUMNS {
        let has_column = validate_presence_column_shape(conn, table, presence_column)?;
        if converged.added(table, presence_column) {
            newly_added.push((table, text_column, presence_column));
        } else if has_column {
            validate_presence_rows(conn, table, text_column, presence_column)?;
        } else {
            add_declared_column(conn, table, presence_column)?;
            newly_added.push((table, text_column, presence_column));
        }
    }

    for (table, text_column, presence_column) in newly_added {
        validate_presence_text_type(conn, table, text_column)?;
        conn.execute(
            &format!(
                "UPDATE {} SET {} = CASE WHEN {} <> '' THEN 1 ELSE 0 END",
                quote_identifier(table)?,
                quote_identifier(presence_column)?,
                quote_identifier(text_column)?,
            ),
            [],
        )?;
    }

    for name in TARGET_PRESENCE_TRIGGERS {
        let sql = declared_sql("trigger", name)?;
        let exists = schema_object_exists(conn, "trigger", name)?;
        if exists && !exact_schema_object_definition(conn, "trigger", name, sql)? {
            return Err(presence_migration_error(format!(
                "{name} has an incompatible schema"
            )));
        }
        if !exists {
            conn.execute_batch(sql)?;
        }
    }
    validate_target_presence_objects(conn)
}

/// Run a specific migration step on its own, as the tests do; the
/// open path goes through `run_migration_step` with the convergence report.
#[cfg(test)]
fn run_migration(conn: &Connection, version: i32) -> MigrationResult<()> {
    run_migration_step(conn, version, &ConvergenceReport::default(), version - 1)
}

/// Run one ordered data step. Every rung's DDL now lives in `SCHEMA_SQL` and
/// arrives through convergence before this is called, so arms 1-8 have
/// nothing left to do; they remain because the loop walks every version and
/// records each as applied.
fn run_migration_step(
    conn: &Connection,
    version: i32,
    converged: &ConvergenceReport,
    from_version: i32,
) -> MigrationResult<()> {
    match version {
        // Version 1: the initial schema. Version 2: segments.staged. Version
        // 3: character cards, card revisions, speaker links and the rework
        // queue - a legacy card table is rebuilt by the startup repair, not
        // here. All declared in SCHEMA_SQL; no-ops.
        1 | 2 | 3 => {}

        // Versions 4 and 5 are burned. Databases in the wild recorded them
        // from abandoned character-card development lineages, and
        // `classify_legacy_character_card_repair` still has to treat a
        // database claiming either as suspect. Reusing them for new work would
        // make a legitimate database indistinguishable from a stray one, so
        // the ladder resumes at 6. These arms exist because the migration loop
        // walks every version in order.
        4 | 5 => {}

        // Version 6: the voice model. Version 7: versioned translation
        // prompts. Version 8: segment revisions, the operation log and
        // segments.edit_revision. All declared in SCHEMA_SQL; no-ops.
        6 | 7 | 8 => {}

        // Version 9: durable dispatch recovery and explicit provenance for
        // terminal operations that predate the ledger.
        9 => install_dispatch_ledger(conn)?,

        // Version 10: exact target-presence state for current rows, revision
        // history and durable drafts. Operation JSON remains version-owned.
        10 => install_target_presence(conn, converged)?,

        // Version 11: a card is the sheet of a narrative character's phase,
        // speaker links become aliases (and their table goes), and a memory
        // may be a client TM. One-way; `<db>.pre-v11` is the way back.
        11 => {
            v11::install_v11(conn, from_version)?;
        }

        _ => {
            return Err(MigrationError::MigrationFailed(
                version,
                "Unknown migration version".to_string(),
            ));
        }
    }

    // Record migration
    conn.execute(
        "INSERT OR IGNORE INTO schema_version (version) VALUES (?)",
        [version],
    )?;

    log::info!("Applied migration version {version}");
    Ok(())
}

const MAX_MIGRATION_BACKUPS: usize = 5;

fn create_migration_backup(
    conn: &Connection,
    database_path: &Path,
    current_version: i32,
) -> MigrationResult<PathBuf> {
    if database_path == Path::new(":memory:") {
        return Err(MigrationError::InMemoryBackup);
    }
    let parent = database_path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(MigrationError::Backup)?;
    let file_name = database_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("housecat.db");
    let (backup_path, reservation) = loop {
        let candidate = unique_backup_path(parent, file_name, current_version);
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => break (candidate, file),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(MigrationError::Backup(error)),
        }
    };
    // Keep the create_new reservation and its authenticated handle through the
    // SQLite backup publication. A pathname reopen without this reservation
    // allows a competitor to replace the zero-byte snapshot between create_new
    // and Connection::open on platforms where unlinking an open file is legal.
    reservation
        .set_len(0)
        .and_then(|_| reservation.sync_all())
        .map_err(MigrationError::Backup)?;
    let reservation_identity =
        backup_file_identity(&reservation).map_err(MigrationError::Backup)?;
    let result = (|| -> MigrationResult<()> {
        if backup_path_identity(&backup_path).map_err(MigrationError::Backup)?
            != reservation_identity
        {
            return Err(MigrationError::Backup(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "migration backup reservation was replaced",
            )));
        }
        let mut dest = Connection::open(&backup_path)
            .map_err(|e| MigrationError::Backup(std::io::Error::other(e)))?;
        let backup = rusqlite::backup::Backup::new(conn, &mut dest)
            .map_err(|e| MigrationError::Backup(std::io::Error::other(e)))?;
        backup
            .run_to_completion(100, std::time::Duration::from_millis(10), None)
            .map_err(|e| MigrationError::Backup(std::io::Error::other(e)))?;
        Ok(())
    })();
    if let Err(error) = result {
        if backup_path_identity(&backup_path).ok() == Some(reservation_identity) {
            let _ = fs::remove_file(&backup_path);
        }
        return Err(error);
    }
    reservation.sync_all().map_err(MigrationError::Backup)?;

    let prefix = format!("{file_name}.bak-v");
    let mut backups: Vec<_> = fs::read_dir(parent)
        .map_err(MigrationError::Backup)?
        .filter_map(Result::ok)
        .filter(|entry| is_owned_backup_name(&entry.file_name().to_string_lossy(), &prefix))
        .collect();
    backups.sort_by_key(|entry| entry.metadata().and_then(|m| m.modified()).ok());
    while backups.len() > MAX_MIGRATION_BACKUPS {
        let old = backups.remove(0);
        fs::remove_file(old.path()).map_err(MigrationError::Backup)?;
    }
    Ok(backup_path)
}

/// Snapshot an existing database before schema creation can mutate it.
pub fn backup_before_schema_initialization(database_path: &Path) -> MigrationResult<PathBuf> {
    if database_path == Path::new(":memory:") || !database_path.exists() {
        return Err(MigrationError::InMemoryBackup);
    }
    let source =
        Connection::open_with_flags(database_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let current = get_version(&source).unwrap_or(0);
    create_migration_backup(&source, database_path, current)
}

fn unique_backup_path(parent: &Path, file_name: &str, version: i32) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let mut path = parent.join(format!("{file_name}.bak-v{version}-{stamp}"));
    let mut attempt = 0u32;
    while path.exists() {
        attempt += 1;
        path = parent.join(format!("{file_name}.bak-v{version}-{stamp}-{attempt}"));
    }
    path
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct BackupFileIdentity {
    #[cfg(unix)]
    device: u64,
    #[cfg(unix)]
    inode: u64,
    #[cfg(not(unix))]
    created: Option<std::time::SystemTime>,
}

fn backup_file_identity(file: &File) -> std::io::Result<BackupFileIdentity> {
    let metadata = file.metadata()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        return Ok(BackupFileIdentity {
            device: metadata.dev(),
            inode: metadata.ino(),
        });
    }
    #[cfg(not(unix))]
    {
        Ok(BackupFileIdentity {
            created: metadata.created().ok(),
        })
    }
}

fn backup_path_identity(path: &Path) -> std::io::Result<BackupFileIdentity> {
    let file = File::open(path)?;
    backup_file_identity(&file)
}

fn is_owned_backup_name(name: &str, prefix: &str) -> bool {
    let Some(suffix) = name.strip_prefix(prefix) else {
        return false;
    };
    let mut parts = suffix.split('-');
    parts
        .next()
        .is_some_and(|version| !version.is_empty() && version.chars().all(|c| c.is_ascii_digit()))
        && parts
            .next()
            .is_some_and(|stamp| !stamp.is_empty() && stamp.chars().all(|c| c.is_ascii_digit()))
        && parts.next().is_none_or(|attempt| {
            !attempt.is_empty()
                && attempt.chars().all(|c| c.is_ascii_digit())
                && parts.next().is_none()
        })
}

/// Whether `table` already has a column named `column`
fn column_exists(conn: &Connection, table: &str, column: &str) -> MigrationResult<bool> {
    let count: i32 = conn.query_row(
        "SELECT COUNT(*) FROM pragma_table_info(?1) WHERE name = ?2",
        [table, column],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CharacterCardLayout {
    Legacy,
    Current,
}

#[derive(Debug, Clone, Copy)]
struct ColumnSpec {
    name: &'static str,
    data_type: &'static str,
    not_null: bool,
    default: Option<&'static str>,
    primary_key: i32,
    hidden: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct ForeignKeySpec {
    table: String,
    from: String,
    to: String,
    on_update: String,
    on_delete: String,
    match_name: String,
}

const PROJECTS_V4_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec {
        name: "id",
        data_type: "TEXT",
        not_null: false,
        default: None,
        primary_key: 1,
        hidden: 0,
    },
    ColumnSpec {
        name: "name",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "source_lang",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "target_lang",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "path",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "settings",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "stats",
        data_type: "TEXT",
        not_null: true,
        default: Some("'{}'"),
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "client_id",
        data_type: "TEXT",
        not_null: false,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
];

const PROJECTS_V5_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec {
        name: "id",
        data_type: "TEXT",
        not_null: false,
        default: None,
        primary_key: 1,
        hidden: 0,
    },
    ColumnSpec {
        name: "name",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "source_lang",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "target_lang",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "created_at",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "modified_at",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "path",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "settings",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "stats",
        data_type: "TEXT",
        not_null: true,
        default: Some("'{}'"),
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "client_id",
        data_type: "TEXT",
        not_null: false,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
];

const PROJECTS_CURRENT_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec {
        name: "id",
        data_type: "TEXT",
        not_null: false,
        default: None,
        primary_key: 1,
        hidden: 0,
    },
    ColumnSpec {
        name: "name",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "source_lang",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "target_lang",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "created_at",
        data_type: "TEXT",
        not_null: true,
        default: Some("strftime('%Y-%m-%dT%H:%M:%SZ','now')"),
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "modified_at",
        data_type: "TEXT",
        not_null: true,
        default: Some("strftime('%Y-%m-%dT%H:%M:%SZ','now')"),
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "path",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "settings",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "stats",
        data_type: "TEXT",
        not_null: true,
        default: Some("'{}'"),
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "client_id",
        data_type: "TEXT",
        not_null: false,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
];

// The pre-SillyTavern character-card branch used SQLite's datetime() spelling
// for the same project timestamps.  It is a distinct, known lineage rather
// than a reason to ignore defaults during admission.
const PROJECTS_HISTORICAL_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec {
        name: "id",
        data_type: "TEXT",
        not_null: false,
        default: None,
        primary_key: 1,
        hidden: 0,
    },
    ColumnSpec {
        name: "name",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "source_lang",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "target_lang",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "created_at",
        data_type: "TEXT",
        not_null: true,
        default: Some("datetime('now')"),
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "modified_at",
        data_type: "TEXT",
        not_null: true,
        default: Some("datetime('now')"),
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "path",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "settings",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "stats",
        data_type: "TEXT",
        not_null: true,
        default: Some("'{}'"),
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "client_id",
        data_type: "TEXT",
        not_null: false,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
];

const LEGACY_CHARACTER_CARD_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec {
        name: "id",
        data_type: "TEXT",
        not_null: false,
        default: None,
        primary_key: 1,
        hidden: 0,
    },
    ColumnSpec {
        name: "name",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "voice_profile",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "created_at",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "updated_at",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
];

const GROUPED_LEGACY_CHARACTER_CARD_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec {
        name: "id",
        data_type: "TEXT",
        not_null: false,
        default: None,
        primary_key: 1,
        hidden: 0,
    },
    ColumnSpec {
        name: "group_id",
        data_type: "TEXT",
        not_null: false,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "name",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "voice_profile",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "vocabulary_notes",
        data_type: "TEXT",
        not_null: false,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "example_segment_ids",
        data_type: "TEXT",
        not_null: true,
        default: Some("'[]'"),
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "created_at",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "updated_at",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
];

const GROUPED_LEGACY_CHARACTER_CARD_DEFAULTED_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec {
        name: "id",
        data_type: "TEXT",
        not_null: false,
        default: None,
        primary_key: 1,
        hidden: 0,
    },
    ColumnSpec {
        name: "group_id",
        data_type: "TEXT",
        not_null: false,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "name",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "voice_profile",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "vocabulary_notes",
        data_type: "TEXT",
        not_null: false,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "example_segment_ids",
        data_type: "TEXT",
        not_null: true,
        default: Some("'[]'"),
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "created_at",
        data_type: "TEXT",
        not_null: true,
        default: Some("datetime('now')"),
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "updated_at",
        data_type: "TEXT",
        not_null: true,
        default: Some("datetime('now')"),
        primary_key: 0,
        hidden: 0,
    },
];

const CURRENT_CHARACTER_CARD_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec {
        name: "id",
        data_type: "TEXT",
        not_null: false,
        default: None,
        primary_key: 1,
        hidden: 0,
    },
    ColumnSpec {
        name: "project_id",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "name",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "data",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "avatar_path",
        data_type: "TEXT",
        not_null: false,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "revision",
        data_type: "INTEGER",
        not_null: true,
        default: Some("1"),
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "created_at",
        data_type: "TEXT",
        not_null: true,
        default: Some("strftime('%Y-%m-%dT%H:%M:%SZ','now')"),
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "modified_at",
        data_type: "TEXT",
        not_null: true,
        default: Some("strftime('%Y-%m-%dT%H:%M:%SZ','now')"),
        primary_key: 0,
        hidden: 0,
    },
];

const PROJECT_CHARACTER_CARDS_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec {
        name: "project_id",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 1,
        hidden: 0,
    },
    ColumnSpec {
        name: "character_card_id",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 2,
        hidden: 0,
    },
];

const CHARACTER_CARD_GROUPS_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec {
        name: "id",
        data_type: "TEXT",
        not_null: false,
        default: None,
        primary_key: 1,
        hidden: 0,
    },
    ColumnSpec {
        name: "name",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "description",
        data_type: "TEXT",
        not_null: false,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "created_at",
        data_type: "TEXT",
        not_null: true,
        default: Some("strftime('%Y-%m-%dT%H:%M:%SZ','now')"),
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "updated_at",
        data_type: "TEXT",
        not_null: true,
        default: Some("strftime('%Y-%m-%dT%H:%M:%SZ','now')"),
        primary_key: 0,
        hidden: 0,
    },
];

const CHARACTER_CARD_GROUPS_HISTORICAL_COLUMNS: &[ColumnSpec] = &[
    ColumnSpec {
        name: "id",
        data_type: "TEXT",
        not_null: false,
        default: None,
        primary_key: 1,
        hidden: 0,
    },
    ColumnSpec {
        name: "name",
        data_type: "TEXT",
        not_null: true,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "description",
        data_type: "TEXT",
        not_null: false,
        default: None,
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "created_at",
        data_type: "TEXT",
        not_null: true,
        default: Some("datetime('now')"),
        primary_key: 0,
        hidden: 0,
    },
    ColumnSpec {
        name: "updated_at",
        data_type: "TEXT",
        not_null: true,
        default: Some("datetime('now')"),
        primary_key: 0,
        hidden: 0,
    },
];

fn known_legacy_character_schema(
    conn: &Connection,
) -> MigrationResult<Option<CharacterCardLayout>> {
    if !table_exists(conn, "projects")? || !table_exists(conn, "character_cards")? {
        return Ok(None);
    }

    let project_signature = exact_table_signature(conn, "projects", PROJECTS_V4_COLUMNS)?
        || exact_table_signature(conn, "projects", PROJECTS_V5_COLUMNS)?
        || exact_table_signature(conn, "projects", PROJECTS_CURRENT_COLUMNS)?
        || exact_table_signature(conn, "projects", PROJECTS_HISTORICAL_COLUMNS)?;
    if !project_signature || !project_foreign_keys_match(conn)? {
        return Ok(None);
    }

    let current_card =
        exact_table_signature(conn, "character_cards", CURRENT_CHARACTER_CARD_COLUMNS)?
            && character_card_foreign_keys_match(conn, CharacterCardLayout::Current)?;
    let simple_legacy =
        exact_table_signature(conn, "character_cards", LEGACY_CHARACTER_CARD_COLUMNS)?;
    let grouped_shape = exact_table_signature(
        conn,
        "character_cards",
        GROUPED_LEGACY_CHARACTER_CARD_COLUMNS,
    )? || exact_table_signature(
        conn,
        "character_cards",
        GROUPED_LEGACY_CHARACTER_CARD_DEFAULTED_COLUMNS,
    )?;
    let grouped_legacy = grouped_shape
        && table_exists(conn, "character_card_groups")?
        && (exact_table_signature(conn, "character_card_groups", CHARACTER_CARD_GROUPS_COLUMNS)?
            || exact_table_signature(
                conn,
                "character_card_groups",
                CHARACTER_CARD_GROUPS_HISTORICAL_COLUMNS,
            )?)
        && foreign_keys_match(conn, "character_card_groups", &[])?;
    let legacy_card = if simple_legacy {
        foreign_keys_match(conn, "character_cards", &[])?
    } else if grouped_legacy {
        character_card_foreign_keys_match(conn, CharacterCardLayout::Legacy)?
    } else {
        false
    };

    let current_relation_exists = table_exists(conn, "project_character_cards")?;
    let current_relation_shape = current_relation_exists
        && exact_table_signature(
            conn,
            "project_character_cards",
            PROJECT_CHARACTER_CARDS_COLUMNS,
        )?;
    let current_relation = current_relation_shape
        && relation_foreign_keys_match(conn, "project_character_cards", "character_cards")?;
    // The original v4/v5 many-to-many table omitted ON DELETE clauses, which
    // SQLite reports as NO ACTION.  It is a separate known source signature;
    // repair always creates the live table with the current CASCADE contract.
    let historical_current_relation = current_relation_shape
        && historical_relation_foreign_keys_match(
            conn,
            "project_character_cards",
            "character_cards",
        )?;
    let archived_relation_exists = table_exists(conn, "project_character_cards_legacy")?;
    let archived_relation_shape = archived_relation_exists
        && exact_table_signature(
            conn,
            "project_character_cards_legacy",
            PROJECT_CHARACTER_CARDS_COLUMNS,
        )?;
    let archived_relation = archived_relation_shape
        && relation_foreign_keys_match(conn, "project_character_cards_legacy", "character_cards")?;
    let historical_archived_relation = archived_relation_shape
        && historical_relation_foreign_keys_match(
            conn,
            "project_character_cards_legacy",
            "character_cards",
        )?;

    // Do not accept a valid relation sibling while silently carrying a
    // malformed known relation object through startup.
    if (current_relation_exists && !historical_current_relation)
        || (archived_relation_exists && !historical_archived_relation)
    {
        return Ok(None);
    }

    if current_card && (current_relation || archived_relation) {
        return Ok(Some(CharacterCardLayout::Current));
    }
    if legacy_card && historical_current_relation {
        return Ok(Some(CharacterCardLayout::Legacy));
    }
    Ok(None)
}

fn project_foreign_keys_match(conn: &Connection) -> MigrationResult<bool> {
    // The two historical project definitions have no FK clauses; the current
    // definition has the one client_id -> clients.id SET NULL relationship.
    if exact_table_signature(conn, "projects", PROJECTS_CURRENT_COLUMNS)?
        || exact_table_signature(conn, "projects", PROJECTS_HISTORICAL_COLUMNS)?
    {
        return foreign_keys_match(
            conn,
            "projects",
            &[ForeignKeySpec {
                table: "clients".into(),
                from: "client_id".into(),
                to: "id".into(),
                on_update: "NO ACTION".into(),
                on_delete: "SET NULL".into(),
                match_name: "NONE".into(),
            }],
        );
    }
    foreign_keys_match(conn, "projects", &[])
}

fn character_card_foreign_keys_match(
    conn: &Connection,
    layout: CharacterCardLayout,
) -> MigrationResult<bool> {
    let expected = match layout {
        CharacterCardLayout::Current => vec![ForeignKeySpec {
            table: "projects".into(),
            from: "project_id".into(),
            to: "id".into(),
            on_update: "NO ACTION".into(),
            on_delete: "CASCADE".into(),
            match_name: "NONE".into(),
        }],
        CharacterCardLayout::Legacy => {
            if exact_table_signature(
                conn,
                "character_cards",
                GROUPED_LEGACY_CHARACTER_CARD_COLUMNS,
            )? || exact_table_signature(
                conn,
                "character_cards",
                GROUPED_LEGACY_CHARACTER_CARD_DEFAULTED_COLUMNS,
            )? {
                vec![ForeignKeySpec {
                    table: "character_card_groups".into(),
                    from: "group_id".into(),
                    to: "id".into(),
                    on_update: "NO ACTION".into(),
                    on_delete: "SET NULL".into(),
                    match_name: "NONE".into(),
                }]
            } else {
                Vec::new()
            }
        }
    };
    foreign_keys_match(conn, "character_cards", &expected)
}

fn relation_foreign_keys_match(
    conn: &Connection,
    table: &str,
    card_table: &str,
) -> MigrationResult<bool> {
    relation_foreign_keys_match_with_delete_action(conn, table, card_table, "CASCADE")
}

fn historical_relation_foreign_keys_match(
    conn: &Connection,
    table: &str,
    card_table: &str,
) -> MigrationResult<bool> {
    if relation_foreign_keys_match(conn, table, card_table)? {
        return Ok(true);
    }
    relation_foreign_keys_match_with_delete_action(conn, table, card_table, "NO ACTION")
}

fn relation_foreign_keys_match_with_delete_action(
    conn: &Connection,
    table: &str,
    card_table: &str,
    delete_action: &str,
) -> MigrationResult<bool> {
    foreign_keys_match(
        conn,
        table,
        &[
            ForeignKeySpec {
                table: card_table.to_owned(),
                from: "character_card_id".into(),
                to: "id".into(),
                on_update: "NO ACTION".into(),
                on_delete: delete_action.into(),
                match_name: "NONE".into(),
            },
            ForeignKeySpec {
                table: "projects".into(),
                from: "project_id".into(),
                to: "id".into(),
                on_update: "NO ACTION".into(),
                on_delete: delete_action.into(),
                match_name: "NONE".into(),
            },
        ],
    )
}

fn foreign_keys_match(
    conn: &Connection,
    table: &str,
    expected: &[ForeignKeySpec],
) -> MigrationResult<bool> {
    let mut actual = foreign_key_signature(conn, table)?;
    actual.sort();
    let mut expected = expected.to_vec();
    expected.sort();
    Ok(actual == expected)
}

fn foreign_key_signature(conn: &Connection, table: &str) -> MigrationResult<Vec<ForeignKeySpec>> {
    let mut stmt = conn.prepare(&format!(
        "PRAGMA foreign_key_list({})",
        quote_identifier(table)?
    ))?;
    let mut rows = stmt.query([])?;
    let mut result = Vec::new();
    while let Some(row) = rows.next()? {
        result.push(ForeignKeySpec {
            table: row.get(2)?,
            from: row.get(3)?,
            to: row.get(4)?,
            on_update: row.get(5)?,
            on_delete: row.get(6)?,
            match_name: row.get(7)?,
        });
    }
    Ok(result)
}

fn exact_table_signature(
    conn: &Connection,
    table: &str,
    expected: &[ColumnSpec],
) -> MigrationResult<bool> {
    if !table_exists(conn, table)? {
        return Ok(false);
    }
    if !table_definition_has_only_modeled_constraints(conn, table)? {
        return Ok(false);
    }
    let mut stmt = conn.prepare(&format!("PRAGMA table_xinfo({})", quote_identifier(table)?))?;
    let actual = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i32>(3)? != 0,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, i32>(5)?,
                row.get::<_, i32>(6)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    if actual.len() != expected.len() {
        return Ok(false);
    }
    Ok(actual.iter().zip(expected).all(|(actual, expected)| {
        actual.0 == expected.name
            && normalize_schema_token(&actual.1) == normalize_schema_token(expected.data_type)
            && actual.2 == expected.not_null
            && normalize_optional_schema_token(actual.3.as_deref())
                == normalize_optional_schema_token(expected.default)
            && actual.4 == expected.primary_key
            && actual.5 == expected.hidden
    }))
}

fn table_definition_has_only_modeled_constraints(
    conn: &Connection,
    table: &str,
) -> MigrationResult<bool> {
    let sql: String = conn.query_row(
        "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = ?1",
        [table],
        |row| row.get(0),
    )?;
    let upper = sql.to_ascii_uppercase();
    // Column metadata and PRAGMA foreign_key_list cover the supported
    // contract.  These other table-level/column-level clauses are not part of
    // any admitted lineage and must not be silently ignored by table_xinfo.
    Ok(!upper.contains("CHECK")
        && !upper.contains("UNIQUE")
        && !upper.contains("COLLATE")
        && !upper.contains("DEFERRABLE")
        && !upper.contains("WITHOUT ROWID")
        && !upper.contains(" STRICT")
        && !upper.contains("AUTOINCREMENT")
        && !upper.contains(" ON CONFLICT")
        && !upper.contains("CONSTRAINT"))
}

fn normalize_optional_schema_token(value: Option<&str>) -> Option<String> {
    value.map(normalize_schema_token)
}

fn normalize_schema_token(value: &str) -> String {
    let characters: Vec<char> = value.chars().collect();
    let mut normalized = String::with_capacity(value.len());
    let mut index = 0;

    while index < characters.len() {
        let character = characters[index];

        // SQL comments are syntax, so ignore them outside quoted literals and
        // identifiers.  An unterminated comment is retained as an invalid
        // marker rather than being allowed to compare equal to a valid token.
        if character == '-' && characters.get(index + 1) == Some(&'-') {
            index += 2;
            while index < characters.len() && characters[index] != '\n' && characters[index] != '\r'
            {
                index += 1;
            }
            continue;
        }
        if character == '/' && characters.get(index + 1) == Some(&'*') {
            index += 2;
            let mut terminated = false;
            while index < characters.len() {
                if characters[index] == '*' && characters.get(index + 1) == Some(&'/') {
                    index += 2;
                    terminated = true;
                    break;
                }
                index += 1;
            }
            if !terminated {
                normalized.push('\0');
            }
            continue;
        }

        // SQLite accepts single-quoted string literals and all three of its
        // identifier quoting forms.  Preserve every byte within these regions
        // (including case and whitespace), while honoring doubled delimiters.
        let closing_delimiter = match character {
            '\'' | '"' | '`' => Some(character),
            '[' => Some(']'),
            _ => None,
        };
        if let Some(closing_delimiter) = closing_delimiter {
            normalized.push(character);
            index += 1;
            let mut terminated = false;
            while index < characters.len() {
                let quoted = characters[index];
                normalized.push(quoted);
                index += 1;
                if quoted != closing_delimiter {
                    continue;
                }

                // SQL escapes single/double/backtick delimiters by doubling
                // them.  Bracket-quoted identifiers close at the first ']'.
                if closing_delimiter != ']' && characters.get(index) == Some(&closing_delimiter) {
                    normalized.push(closing_delimiter);
                    index += 1;
                    continue;
                }
                terminated = true;
                break;
            }
            if !terminated {
                normalized.push('\0');
            }
            continue;
        }

        index += 1;
        if character.is_whitespace() {
            continue;
        }
        normalized.extend(character.to_lowercase());
    }

    normalized
}

fn quote_identifier(value: &str) -> MigrationResult<String> {
    if value.is_empty() || value.contains('\0') {
        return Err(MigrationError::MigrationFailed(
            0,
            "invalid identifier".into(),
        ));
    }
    Ok(format!("\"{}\"", value.replace('\"', "\"\"")))
}

fn table_exists(conn: &Connection, table: &str) -> MigrationResult<bool> {
    let count: i32 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
        [table],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

#[cfg(test)]
#[path = "migrations_convergence_tests.rs"]
mod convergence_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{schema::SCHEMA_SQL, Database};
    use rusqlite::OptionalExtension;
    use std::time::{SystemTime, UNIX_EPOCH};
    use tempfile::tempdir;
    use uuid::Uuid;

    fn schema8_connection() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute_batch(SCHEMA_SQL).unwrap();
        for version in 2..=8 {
            run_migration(&conn, version).unwrap();
        }
        assert_eq!(get_version(&conn).unwrap(), 8);
        assert_eq!(row_count(&conn, "operation_dispatch_meta").unwrap(), 0);
        conn
    }

    fn schema9_connection() -> Connection {
        let conn = schema8_connection();
        run_migration(&conn, 9).unwrap();
        assert_eq!(get_version(&conn).unwrap(), 9);
        assert_eq!(
            conn.query_row(
                "SELECT singleton,installed_schema FROM operation_dispatch_meta",
                [],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
            )
            .unwrap(),
            (1, 9)
        );
        conn
    }

    fn insert_dispatch_project(conn: &Connection, project_id: &str) {
        conn.execute(
            "INSERT INTO projects(id,name,source_lang,target_lang,path,settings)
             VALUES (?1,'Dispatch fixture','en','ja','fixture','{}')",
            [project_id],
        )
        .unwrap();
    }

    fn insert_terminal_operation(
        conn: &Connection,
        operation_id: &str,
        kind: &str,
        project_id: &str,
    ) {
        let request_json =
            format!(r#"{{"operation_id":"{operation_id}","project_id":"{project_id}"}}"#);
        conn.execute(
            "INSERT INTO operations(
                id,kind,actor_id,request_schema,request_sha256,request_json,
                outcome_json,created_at,committed_at
             ) VALUES (?1,?2,'desktop:local',1,'fixture-hash',?3,
                       '{\"rejected\":{\"code\":\"fixture\",\"message\":\"preserved\"}}',
                       '2026-09-08T00:00:00Z','2026-09-08T00:00:01Z')",
            (operation_id, kind, request_json),
        )
        .unwrap();
    }

    fn target_presence_predecessor() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE schema_version(version INTEGER PRIMARY KEY);
             INSERT INTO schema_version VALUES (9);
             CREATE TABLE segments(id TEXT PRIMARY KEY, target TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT 'draft');
             CREATE TABLE segment_revisions(id TEXT PRIMARY KEY, target_text TEXT NOT NULL);
             CREATE TABLE edit_drafts(client_id TEXT PRIMARY KEY, latest_target TEXT NOT NULL);
             INSERT INTO segments VALUES ('empty-translated','','translated'),('text-draft','translated text','draft');
             INSERT INTO segment_revisions VALUES ('empty-revision',''),('text-revision','historical text');
             INSERT INTO edit_drafts VALUES ('empty-draft',''),('text-draft','unsaved text');",
        )
        .unwrap();
        conn
    }

    #[test]
    fn test_get_version() {
        let db = Database::in_memory().unwrap();
        let conn = db.get().unwrap();
        let version = get_version(&conn).unwrap();
        assert_eq!(version, 1);
    }

    #[test]
    fn migrating_a_freshly_created_schema_succeeds() {
        let db = Database::in_memory().unwrap();
        let mut conn = db.get().unwrap();

        assert_eq!(row_count(&conn, "operation_dispatch_meta").unwrap(), 0);
        migrate(&mut conn).unwrap();

        assert_eq!(get_version(&conn).unwrap(), SCHEMA_VERSION);
        assert!(column_exists(&conn, "segments", "staged").unwrap());
        assert!(column_exists(&conn, "restore_journal", "publish_path").unwrap());
        assert!(column_exists(&conn, "restore_journal", "publish_state").unwrap());
        assert_eq!(row_count(&conn, "operation_dispatch_legacy").unwrap(), 0);
        assert_eq!(
            conn.query_row(
                "SELECT singleton,installed_schema FROM operation_dispatch_meta",
                [],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
            )
            .unwrap(),
            (1, 9)
        );
        assert!(exact_schema_object_definition(
            &conn,
            "table",
            "operation_dispatches",
            declared_sql("table", "operation_dispatches").unwrap()
        )
        .unwrap());
        assert!(exact_schema_object_definition(
            &conn,
            "index",
            "idx_operation_dispatches_recovery",
            declared_sql("index", "idx_operation_dispatches_recovery").unwrap()
        )
        .unwrap());
        assert!(exact_schema_object_definition(
            &conn,
            "table",
            "operation_dispatch_legacy",
            declared_sql("table", "operation_dispatch_legacy").unwrap()
        )
        .unwrap());
        assert!(exact_schema_object_definition(
            &conn,
            "table",
            "operation_dispatch_meta",
            declared_sql("table", "operation_dispatch_meta").unwrap()
        )
        .unwrap());
        validate_target_presence_objects(&conn).unwrap();
    }

    #[test]
    fn migration_10_backfills_text_only_presence_independent_of_status_and_guards_writes() {
        let conn = target_presence_predecessor();
        run_migration(&conn, 10).unwrap();

        assert_eq!(get_version(&conn).unwrap(), 10);
        assert_eq!(
            conn.query_row(
                "SELECT target_present FROM segments WHERE id='empty-translated'",
                [],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
            0
        );
        assert_eq!(
            conn.query_row(
                "SELECT target_present FROM segments WHERE id='text-draft'",
                [],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
            1
        );
        assert_eq!(
            conn.query_row(
                "SELECT target_present FROM segment_revisions WHERE id='text-revision'",
                [],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
            1
        );
        assert_eq!(
            conn.query_row(
                "SELECT latest_target_present FROM edit_drafts WHERE client_id='empty-draft'",
                [],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
            0
        );
        validate_target_presence_objects(&conn).unwrap();

        assert!(conn
            .execute(
                "INSERT INTO segments(id,target) VALUES ('legacy-writer','nonempty')",
                []
            )
            .is_err());
        assert!(conn
            .execute("UPDATE segments SET target='' WHERE id='text-draft'", [])
            .is_ok());
        assert!(conn
            .execute(
                "UPDATE segments SET target='nonempty' WHERE id='empty-translated'",
                []
            )
            .is_err());
        assert!(conn.execute("INSERT INTO segment_revisions(id,target_text,target_present) VALUES ('blob',CAST(X'' AS BLOB),1)", []).is_err());
        assert!(conn.execute("INSERT INTO edit_drafts(client_id,latest_target,latest_target_present) VALUES ('intentional-empty','',1)", []).is_ok());
    }

    #[test]
    fn migration_10_rolls_back_all_columns_and_version_for_an_incompatible_named_trigger() {
        let mut conn = target_presence_predecessor();
        conn.execute_batch(
            "CREATE TABLE operations(id TEXT PRIMARY KEY,request_json TEXT,outcome_json TEXT);
             CREATE TABLE operation_changes(operation_id TEXT,before_json TEXT,after_json TEXT);
             CREATE TABLE operation_dispatches(operation_id TEXT PRIMARY KEY,request_json TEXT);
             INSERT INTO operations VALUES ('op','request-v1-bytes','outcome-v1-bytes');
             INSERT INTO operation_changes VALUES ('op','before-v1-bytes','after-v1-bytes');
             INSERT INTO operation_dispatches VALUES ('op','dispatch-v1-bytes');
             CREATE TRIGGER validate_edit_drafts_target_presence_update
             BEFORE UPDATE ON edit_drafts BEGIN SELECT 1; END;",
        )
        .unwrap();
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        let error = run_migration(&tx, 10).unwrap_err();
        assert!(error.to_string().contains("incompatible schema"));
        tx.rollback().unwrap();

        assert_eq!(get_version(&conn).unwrap(), 9);
        for (table, _, presence_column) in TARGET_PRESENCE_COLUMNS {
            assert!(!column_exists(&conn, table, presence_column).unwrap());
        }
        assert_eq!(
            conn.query_row(
                "SELECT target FROM segments WHERE id='text-draft'",
                [],
                |row| row.get::<_, String>(0)
            )
            .unwrap(),
            "translated text"
        );
        assert_eq!(
            conn.query_row(
                "SELECT o.request_json,o.outcome_json,c.before_json,c.after_json,d.request_json
                 FROM operations o JOIN operation_changes c ON c.operation_id=o.id
                 JOIN operation_dispatches d ON d.operation_id=o.id",
                [],
                |row| Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                )),
            )
            .unwrap(),
            (
                "request-v1-bytes".to_owned(),
                "outcome-v1-bytes".to_owned(),
                "before-v1-bytes".to_owned(),
                "after-v1-bytes".to_owned(),
                "dispatch-v1-bytes".to_owned(),
            )
        );
    }

    #[test]
    fn current_schema_10_missing_presence_trigger_fails_closed() {
        // A trigger that is merely missing is regained by convergence (see
        // convergence_tests); one that exists with the wrong shape is still
        // refused, and that is what fails closed here.
        let db = Database::in_memory().unwrap();
        let mut conn = db.get().unwrap();
        migrate(&mut conn).unwrap();
        conn.execute_batch(
            "DROP TRIGGER validate_segments_target_presence_update;
             CREATE TRIGGER validate_segments_target_presence_update
             BEFORE UPDATE ON segments BEGIN SELECT 1; END;",
        )
        .unwrap();
        let error = migrate(&mut conn).unwrap_err();
        assert!(error.to_string().contains("missing or has an incompatible"));
        assert_eq!(get_version(&conn).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn migration_10_rejects_non_text_legacy_rows_and_rolls_back_every_column() {
        for corrupt in [
            "UPDATE segments SET target=CAST(X'' AS BLOB) WHERE id='empty-translated'",
            "UPDATE segment_revisions SET target_text=CAST(X'61' AS BLOB) WHERE id='text-revision'",
            "UPDATE edit_drafts SET latest_target=CAST(X'' AS BLOB) WHERE client_id='empty-draft'",
        ] {
            let mut conn = target_presence_predecessor();
            conn.execute(corrupt, []).unwrap();
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .unwrap();
            let error = run_migration(&tx, 10).unwrap_err().to_string();
            assert!(error.contains("invalid target presence data"), "{error}");
            tx.rollback().unwrap();

            assert_eq!(get_version(&conn).unwrap(), 9);
            for (table, _, presence_column) in TARGET_PRESENCE_COLUMNS {
                assert!(!column_exists(&conn, table, presence_column).unwrap());
            }
        }
    }

    #[test]
    fn migration_10_rejects_an_incompatible_preexisting_column_before_mutation() {
        let mut conn = target_presence_predecessor();
        conn.execute_batch(
            "ALTER TABLE segments ADD COLUMN target_present INTEGER NOT NULL DEFAULT 0;",
        )
        .unwrap();
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        let error = run_migration(&tx, 10).unwrap_err().to_string();
        assert!(error.contains("incompatible schema"), "{error}");
        tx.rollback().unwrap();
        assert_eq!(get_version(&conn).unwrap(), 9);
        assert!(!column_exists(&conn, "segment_revisions", "target_present").unwrap());
        assert!(!column_exists(&conn, "edit_drafts", "latest_target_present").unwrap());
    }

    #[test]
    fn migration_10_rejects_a_presence_column_with_extra_constraints() {
        let mut conn = target_presence_predecessor();
        conn.execute_batch(
            "ALTER TABLE segments ADD COLUMN target_present INTEGER NOT NULL DEFAULT 0
             CHECK (target_present IN (0, 1)) CHECK (target_present = 0);",
        )
        .unwrap();
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        let error = run_migration(&tx, 10).unwrap_err().to_string();
        assert!(error.contains("incompatible schema"), "{error}");
        tx.rollback().unwrap();

        assert_eq!(get_version(&conn).unwrap(), 9);
        assert!(!column_exists(&conn, "segment_revisions", "target_present").unwrap());
        assert!(!column_exists(&conn, "edit_drafts", "latest_target_present").unwrap());
    }

    #[test]
    fn migration_10_preserves_exact_preexisting_presence_and_backfills_only_new_columns() {
        let conn = target_presence_predecessor();
        conn.execute_batch(
            "ALTER TABLE segments ADD COLUMN target_present INTEGER NOT NULL DEFAULT 0
             CHECK (target_present IN (0, 1));
             UPDATE segments SET target_present=1 WHERE id IN ('empty-translated','text-draft');",
        )
        .unwrap();

        run_migration(&conn, 10).unwrap();

        assert_eq!(
            conn.query_row(
                "SELECT target || ':' || target_present FROM segments
                 WHERE id='empty-translated'",
                [],
                |row| row.get::<_, String>(0)
            )
            .unwrap(),
            ":1"
        );
        assert_eq!(
            conn.query_row(
                "SELECT target || ':' || target_present FROM segments WHERE id='text-draft'",
                [],
                |row| row.get::<_, String>(0)
            )
            .unwrap(),
            "translated text:1"
        );
        assert_eq!(
            conn.query_row(
                "SELECT target_present FROM segment_revisions WHERE id='text-revision'",
                [],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
            1
        );
        assert_eq!(
            conn.query_row(
                "SELECT latest_target_present FROM edit_drafts WHERE client_id='empty-draft'",
                [],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
            0
        );
        validate_target_presence_objects(&conn).unwrap();
    }

    #[test]
    fn schema_10_keeps_schema_9_terminal_dispatch_admission_active() {
        let db = Database::in_memory().unwrap();
        let mut conn = db.get().unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(get_version(&conn).unwrap(), SCHEMA_VERSION);

        let project_id = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
        let operation_id = "77777777-7777-4777-8777-777777777777";
        insert_dispatch_project(&conn, project_id);
        let request_json = format!(
            r#"{{"request_schema":1,"kind":"edit_segment_batch","actor_id":"desktop:local","project_id":"{project_id}"}}"#
        );
        let request_sha256 = hex::encode(Sha256::digest(request_json.as_bytes()));
        conn.execute(
            "INSERT INTO operations(
                id,kind,actor_id,request_schema,request_sha256,request_json,
                outcome_json,created_at,committed_at
             ) VALUES (?1,'edit_segment_batch','desktop:local',1,?2,?3,
                       '{\"rejected\":{\"code\":\"fixture\",\"message\":\"preserved\"}}',
                       '2026-09-08T00:00:00Z','2026-09-08T00:00:01Z')",
            (operation_id, &request_sha256, &request_json),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO operation_dispatches(
                operation_id,project_id,kind,actor_id,request_schema,
                request_sha256,request_json,state,created_at,completed_at,acknowledged_at
             ) VALUES (?1,?2,'edit_segment_batch','desktop:local',1,
                       ?3,?4,'completed',
                       '2026-09-08T00:00:00Z','2026-09-08T00:00:01Z','2026-09-08T00:00:02Z')",
            (operation_id, project_id, request_sha256, request_json),
        )
        .unwrap();
        assert!(!requires_compatibility_mutation(&conn).unwrap());

        conn.execute("DELETE FROM operations WHERE id=?", [operation_id])
            .unwrap();
        let error = requires_compatibility_mutation(&conn)
            .unwrap_err()
            .to_string();
        assert!(error.contains("terminal operation"), "{error}");
        assert_eq!(get_version(&conn).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn migration_9_preserves_schema8_operation_outcome_and_history_and_marks_it_once() {
        let mut conn = schema8_connection();
        let project_id = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
        let operation_id = "11111111-1111-4111-8111-111111111111";
        insert_dispatch_project(&conn, project_id);
        insert_terminal_operation(&conn, operation_id, "edit_segment_batch", project_id);
        conn.execute(
            "INSERT INTO operation_changes(
                operation_id,ordinal,entity_kind,entity_id,before_revision,
                after_revision,before_json,after_json
             ) VALUES (?1,0,'segment','segment-a',4,5,'{\"target\":\"old\"}','{\"target\":\"new\"}')",
            [operation_id],
        )
        .unwrap();

        run_migration(&conn, 9).unwrap();

        let operation: (String, String, String, String) = conn
            .query_row(
                "SELECT request_json,outcome_json,created_at,committed_at
                 FROM operations WHERE id=?1",
                [operation_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap();
        assert_eq!(
            operation,
            (
                format!(r#"{{"operation_id":"{operation_id}","project_id":"{project_id}"}}"#),
                r#"{"rejected":{"code":"fixture","message":"preserved"}}"#.into(),
                "2026-09-08T00:00:00Z".into(),
                "2026-09-08T00:00:01Z".into(),
            )
        );
        let history: (i64, i64, String, String) = conn
            .query_row(
                "SELECT before_revision,after_revision,before_json,after_json
                 FROM operation_changes WHERE operation_id=?1 AND ordinal=0",
                [operation_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap();
        assert_eq!(
            history,
            (
                4,
                5,
                r#"{"target":"old"}"#.into(),
                r#"{"target":"new"}"#.into()
            )
        );
        assert_eq!(
            conn.query_row(
                "SELECT COUNT(*) FROM operation_dispatch_legacy WHERE operation_id=?1",
                [operation_id],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
            1
        );

        insert_terminal_operation(&conn, "unknown-after-v9", "future_operation", project_id);
        migrate(&mut conn).unwrap();
        assert_eq!(row_count(&conn, "operation_dispatch_legacy").unwrap(), 1);
    }

    #[test]
    fn schema9_missing_marker_fails_closed_without_relabeling_post9_operations() {
        let mut conn = schema8_connection();
        let project_id = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
        insert_dispatch_project(&conn, project_id);
        run_migration(&conn, 9).unwrap();
        insert_terminal_operation(
            &conn,
            "22222222-2222-4222-8222-222222222222",
            "edit_segment_grid_batch",
            project_id,
        );
        conn.execute("DELETE FROM operation_dispatch_meta", [])
            .unwrap();

        let error = migrate(&mut conn).unwrap_err().to_string();
        assert!(error.contains("missing, duplicate, or invalid"), "{error}");
        assert_eq!(row_count(&conn, "operation_dispatch_legacy").unwrap(), 0);
        assert_eq!(get_version(&conn).unwrap(), 9);
        assert_eq!(row_count(&conn, "operations").unwrap(), 1);
    }

    #[test]
    fn schema9_missing_meta_table_is_ambiguous_even_when_ledger_tables_are_empty() {
        let conn = schema9_connection();
        conn.execute("DROP TABLE operation_dispatch_meta", [])
            .unwrap();

        let error = requires_compatibility_mutation(&conn)
            .unwrap_err()
            .to_string();
        assert!(error.contains("automatic repair is unsafe"), "{error}");
        assert_eq!(row_count(&conn, "operation_dispatch_legacy").unwrap(), 0);
        assert_eq!(row_count(&conn, "operations").unwrap(), 0);
    }

    #[test]
    fn startup_rejects_missing_v9_marker_before_schema_sql_can_recreate_ledger_tables() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("missing-v9-marker.db");
        let project_id = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
        {
            let mut conn = Connection::open(&path).unwrap();
            conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
            conn.execute_batch(SCHEMA_SQL).unwrap();
            for version in 2..=8 {
                run_migration(&conn, version).unwrap();
            }
            insert_dispatch_project(&conn, project_id);
            run_migration(&conn, 9).unwrap();
            insert_terminal_operation(
                &conn,
                "missing-marker-operation",
                "edit_segment_batch",
                project_id,
            );
            conn.execute_batch(
                "DROP INDEX idx_operation_dispatches_recovery;
                 DROP TABLE operation_dispatches;
                 DROP TABLE operation_dispatch_legacy;
                 DROP TABLE operation_dispatch_meta;",
            )
            .unwrap();
        }

        let error = match Database::new(path.clone()) {
            Ok(_) => panic!("missing v9 provenance was admitted"),
            Err(error) => error.to_string(),
        };
        assert!(error.contains("automatic repair is unsafe"), "{error}");

        let raw = Connection::open(&path).unwrap();
        assert!(!table_exists(&raw, "operation_dispatches").unwrap());
        assert!(!table_exists(&raw, "operation_dispatch_legacy").unwrap());
        assert!(!table_exists(&raw, "operation_dispatch_meta").unwrap());
        assert_eq!(row_count(&raw, "operations").unwrap(), 1);
        assert_eq!(get_version(&raw).unwrap(), 9);
    }

    #[test]
    fn schema9_unmarked_known_batch_terminal_is_corruption() {
        let conn = schema8_connection();
        let project_id = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
        insert_dispatch_project(&conn, project_id);
        run_migration(&conn, 9).unwrap();
        insert_terminal_operation(
            &conn,
            "33333333-3333-4333-8333-333333333333",
            "undo_segment_batch",
            project_id,
        );

        let error = requires_compatibility_mutation(&conn)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("neither a dispatch row nor pre-v9 provenance"),
            "{error}"
        );
        assert_eq!(row_count(&conn, "operation_dispatch_legacy").unwrap(), 0);
    }

    /// Contract M1: a known batch operation whose dispatch row cascaded away
    /// with its project stays admissible when an operation_project_provenance
    /// decision names it; without the decision it is still refused.
    #[test]
    fn a_dispatchless_batch_operation_opens_only_with_a_provenance_decision() {
        let directory = tempdir().unwrap();
        let path = directory.path().join("provenance-open.db");
        let operation_id = "44444444-4444-4444-8444-444444444444";
        {
            let db = Database::new(path.clone()).unwrap();
            let conn = db.get().unwrap();
            let project_id = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
            insert_dispatch_project(&conn, project_id);
            insert_terminal_operation(&conn, operation_id, "edit_segment_batch", project_id);
            // The dispatch row is gone (as after a project deletion); no
            // legacy marker, no decision.
        }
        let error = match Database::new(path.clone()) {
            Ok(_) => panic!("an unprovenanced batch operation was admitted"),
            Err(error) => error.to_string(),
        };
        assert!(
            error.contains("neither a dispatch row nor pre-v9 provenance"),
            "{error}"
        );
        {
            let raw = Connection::open(&path).unwrap();
            raw.execute(
                "INSERT INTO operation_project_provenance (
                    decision_id, operation_id, decision_sequence, supersedes_decision_id,
                    classification, kind, request_schema, actor_id, request_sha256,
                    document_context, evidence_origin, evidence_references, decided_by, decided_at
                 ) VALUES (?1, ?2, 0, NULL, ?3, 'edit_segment_batch', 1, 'desktop:local', ?4,
                           '{\"kind\":\"legacy_unbound\",\"references\":[]}', 'service', '[]',
                           'service:delete_project', '2026-09-09T00:00:00Z')",
                (
                    Uuid::new_v4().to_string(),
                    operation_id,
                    r#"{"kind":"project_deleted","project_id":"aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa"}"#,
                    "a".repeat(64),
                ),
            )
            .unwrap();
        }
        let db = Database::new(path.clone()).unwrap();
        let conn = db.get().unwrap();
        assert_eq!(get_version(&conn).unwrap(), SCHEMA_VERSION);
        assert_eq!(row_count(&conn, "operations").unwrap(), 1);
        assert_eq!(row_count(&conn, "operation_dispatch_legacy").unwrap(), 0);
        assert!(!requires_compatibility_mutation(&conn).unwrap());
    }

    #[test]
    fn schema9_recreates_only_missing_additive_ledger_objects() {
        let mut conn = schema9_connection();
        conn.execute_batch(
            "DROP INDEX idx_operation_dispatches_recovery;
             DROP TABLE operation_dispatches;
             DROP TABLE operation_dispatch_legacy;",
        )
        .unwrap();

        assert!(requires_compatibility_mutation(&conn).unwrap());
        migrate(&mut conn).unwrap();

        assert!(table_exists(&conn, "operation_dispatches").unwrap());
        assert!(table_exists(&conn, "operation_dispatch_legacy").unwrap());
        assert!(schema_object_exists(&conn, "index", "idx_operation_dispatches_recovery").unwrap());
        assert_eq!(row_count(&conn, "operation_dispatch_legacy").unwrap(), 0);
        assert!(!requires_compatibility_mutation(&conn).unwrap());
    }

    #[test]
    fn schema9_refuses_to_invent_a_missing_legacy_table_beside_operations() {
        let conn = schema8_connection();
        let project_id = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
        insert_dispatch_project(&conn, project_id);
        insert_terminal_operation(&conn, "legacy-op", "future_operation", project_id);
        run_migration(&conn, 9).unwrap();
        conn.execute("DROP TABLE operation_dispatch_legacy", [])
            .unwrap();

        let error = requires_compatibility_mutation(&conn)
            .unwrap_err()
            .to_string();
        assert!(error.contains("provenance cannot be recovered"), "{error}");
    }

    #[test]
    fn schema9_dispatch_constraints_and_project_delete_policy_are_enforced() {
        let conn = schema8_connection();
        let project_id = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
        insert_dispatch_project(&conn, project_id);
        run_migration(&conn, 9).unwrap();

        let insert = |state: &str, completed_at: Option<&str>, acknowledged_at: Option<&str>| {
            conn.execute(
                "INSERT INTO operation_dispatches(
                    operation_id,project_id,kind,actor_id,request_schema,
                    request_sha256,request_json,state,created_at,completed_at,acknowledged_at
                 ) VALUES (
                    lower(hex(randomblob(16))),?1,'future_operation','desktop:local',1,
                    'hash','{}',?2,'2026-09-08T00:00:00Z',?3,?4
                 )",
                (project_id, state, completed_at, acknowledged_at),
            )
        };
        assert!(insert("pending", Some("done"), None).is_err());
        assert!(insert("completed", None, None).is_err());
        assert!(insert("pending", None, Some("ack")).is_err());
        assert!(insert("completed", Some("done"), Some("ack")).is_ok());
        assert_eq!(row_count(&conn, "operation_dispatches").unwrap(), 1);

        conn.execute("DELETE FROM projects WHERE id=?1", [project_id])
            .unwrap();
        assert_eq!(row_count(&conn, "operation_dispatches").unwrap(), 0);
    }

    #[test]
    fn schema9_accepts_a_valid_completed_acknowledgement() {
        let conn = schema8_connection();
        let project_id = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
        let operation_id = "77777777-7777-4777-8777-777777777777";
        insert_dispatch_project(&conn, project_id);
        run_migration(&conn, 9).unwrap();
        let request_json = format!(
            r#"{{"request_schema":1,"kind":"edit_segment_batch","actor_id":"desktop:local","project_id":"{project_id}"}}"#
        );
        let request_sha256 = hex::encode(Sha256::digest(request_json.as_bytes()));
        conn.execute(
            "INSERT INTO operations(
                id,kind,actor_id,request_schema,request_sha256,request_json,
                outcome_json,created_at,committed_at
             ) VALUES (?1,'edit_segment_batch','desktop:local',1,?2,?3,
                       '{\"rejected\":{\"code\":\"fixture\",\"message\":\"preserved\"}}',
                       '2026-09-08T00:00:00Z','2026-09-08T00:00:01Z')",
            (operation_id, &request_sha256, &request_json),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO operation_dispatches(
                operation_id,project_id,kind,actor_id,request_schema,
                request_sha256,request_json,state,created_at,completed_at,acknowledged_at
             ) VALUES (?1,?2,'edit_segment_batch','desktop:local',1,
                       ?3,?4,'completed',
                       '2026-09-08T00:00:00Z','2026-09-08T00:00:01Z','2026-09-08T00:00:02Z')",
            (operation_id, project_id, request_sha256, request_json),
        )
        .unwrap();

        assert!(!requires_compatibility_mutation(&conn).unwrap());
    }

    #[test]
    fn schema9_rejects_known_dispatch_canonical_identity_and_checksum_corruption() {
        let project_id = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
        let other_project_id = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
        let cases = [
            (
                "missing project",
                r#"{"request_schema":1,"kind":"edit_segment_batch","actor_id":"desktop:local"}"#,
                project_id,
                None,
            ),
            (
                "null actor",
                r#"{"request_schema":1,"kind":"edit_segment_batch","actor_id":null,"project_id":"aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa"}"#,
                project_id,
                None,
            ),
            (
                "wrong project",
                r#"{"request_schema":1,"kind":"edit_segment_batch","actor_id":"desktop:local","project_id":"aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa"}"#,
                other_project_id,
                None,
            ),
            (
                "wrong kind",
                r#"{"request_schema":1,"kind":"undo_segment_batch","actor_id":"desktop:local","project_id":"aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa"}"#,
                project_id,
                None,
            ),
            (
                "wrong schema type",
                r#"{"request_schema":"1","kind":"edit_segment_batch","actor_id":"desktop:local","project_id":"aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa"}"#,
                project_id,
                None,
            ),
            (
                "wrong checksum",
                r#"{"request_schema":1,"kind":"edit_segment_batch","actor_id":"desktop:local","project_id":"aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa"}"#,
                project_id,
                Some("not-the-request-hash"),
            ),
        ];
        for (label, request_json, dispatch_project, forced_hash) in cases {
            let conn = schema9_connection();
            insert_dispatch_project(&conn, project_id);
            insert_dispatch_project(&conn, other_project_id);
            let request_hash = forced_hash
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| hex::encode(Sha256::digest(request_json.as_bytes())));
            conn.execute(
                "INSERT INTO operation_dispatches(
                    operation_id,project_id,kind,actor_id,request_schema,
                    request_sha256,request_json,state,created_at
                 ) VALUES (?1,?2,'edit_segment_batch','desktop:local',1,?3,?4,
                           'pending','2026-09-08T00:00:00Z')",
                (
                    Uuid::new_v4().to_string(),
                    dispatch_project,
                    request_hash,
                    request_json,
                ),
            )
            .unwrap();
            let result = requires_compatibility_mutation(&conn);
            assert!(result.is_err(), "{label}: unexpectedly accepted");
            let error = result.unwrap_err().to_string();
            assert!(error.contains("known batch dispatch"), "{label}: {error}");
        }
    }

    #[test]
    fn schema9_does_not_structurally_decode_unknown_future_dispatch_requests() {
        let conn = schema9_connection();
        let project_id = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
        insert_dispatch_project(&conn, project_id);
        conn.execute(
            "INSERT INTO operation_dispatches(
                operation_id,project_id,kind,actor_id,request_schema,
                request_sha256,request_json,state,created_at
             ) VALUES (?1,?2,'future_batch_kind','desktop:local',7,
                       'future-owned-checksum','future-owned-payload','pending',
                       '2026-09-08T00:00:00Z')",
            (Uuid::new_v4().to_string(), project_id),
        )
        .unwrap();
        assert!(!requires_compatibility_mutation(&conn).unwrap());
    }

    #[test]
    fn migration9_sql_failure_rolls_back_version_snapshot_and_preserved_history() {
        let mut conn = schema8_connection();
        let project_id = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
        let operation_id = "44444444-4444-4444-8444-444444444444";
        conn.execute("ALTER TABLE segments DROP COLUMN edit_revision", [])
            .unwrap();
        assert!(!column_exists(&conn, "segments", "edit_revision").unwrap());
        insert_dispatch_project(&conn, project_id);
        insert_terminal_operation(&conn, operation_id, "edit_segment_batch", project_id);
        conn.execute(
            "INSERT INTO operation_changes(
                operation_id,ordinal,entity_kind,entity_id,before_json,after_json
             ) VALUES (?1,0,'segment','segment-a','before-original','after-original')",
            [operation_id],
        )
        .unwrap();
        conn.execute_batch(
            "CREATE TRIGGER fail_dispatch_meta_install
             BEFORE INSERT ON operation_dispatch_meta
             BEGIN SELECT RAISE(FAIL, 'injected migration9 failure'); END;",
        )
        .unwrap();

        assert!(migrate(&mut conn).is_err());
        assert_eq!(get_version(&conn).unwrap(), 8);
        assert!(!column_exists(&conn, "segments", "edit_revision").unwrap());
        assert_eq!(row_count(&conn, "operation_dispatch_legacy").unwrap(), 0);
        assert_eq!(row_count(&conn, "operation_dispatch_meta").unwrap(), 0);
        assert_eq!(
            conn.query_row(
                "SELECT before_json || ':' || after_json FROM operation_changes
                 WHERE operation_id=?1",
                [operation_id],
                |row| row.get::<_, String>(0)
            )
            .unwrap(),
            "before-original:after-original"
        );
        assert_eq!(
            conn.query_row(
                "SELECT outcome_json FROM operations WHERE id=?1",
                [operation_id],
                |row| row.get::<_, String>(0)
            )
            .unwrap(),
            r#"{"rejected":{"code":"fixture","message":"preserved"}}"#
        );
    }

    #[test]
    fn schema8_dispatch_data_is_rejected_without_advancing_or_relabeling() {
        let mut conn = schema8_connection();
        let project_id = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
        insert_dispatch_project(&conn, project_id);
        conn.execute(
            "INSERT INTO operation_dispatches(
                operation_id,project_id,kind,actor_id,request_schema,
                request_sha256,request_json,state,created_at
             ) VALUES ('preexisting',?1,'edit_segment_batch','desktop:local',1,
                       'hash','{}','pending','2026-09-08T00:00:00Z')",
            [project_id],
        )
        .unwrap();

        let error = migrate(&mut conn).unwrap_err().to_string();
        assert!(
            error.contains("unexpected operation_dispatches data"),
            "{error}"
        );
        assert_eq!(get_version(&conn).unwrap(), 8);
        assert_eq!(row_count(&conn, "operation_dispatches").unwrap(), 1);
        assert_eq!(row_count(&conn, "operation_dispatch_legacy").unwrap(), 0);
        assert_eq!(row_count(&conn, "operation_dispatch_meta").unwrap(), 0);
    }

    #[test]
    fn full_8_to_10_file_backup_contains_original_operation_and_history() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("schema8-operation.db");
        let mut conn = Connection::open(&path).unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute_batch(SCHEMA_SQL).unwrap();
        for version in 2..=8 {
            run_migration(&conn, version).unwrap();
        }
        let project_id = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
        let operation_id = "55555555-5555-4555-8555-555555555555";
        insert_dispatch_project(&conn, project_id);
        insert_terminal_operation(&conn, operation_id, "edit_segment_batch", project_id);
        conn.execute(
            "INSERT INTO operation_changes(
                operation_id,ordinal,entity_kind,entity_id,before_json,after_json
             ) VALUES (?1,0,'segment','segment-backup','before-backup','after-backup')",
            [operation_id],
        )
        .unwrap();

        migrate_with_backup(&mut conn, &path).unwrap();
        assert_eq!(get_version(&conn).unwrap(), SCHEMA_VERSION);
        assert_eq!(row_count(&conn, "operation_dispatch_legacy").unwrap(), 1);
        drop(conn);

        let backup = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|candidate| {
                candidate
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("schema8-operation.db.bak-v8-")
            })
            .expect("migration 9 backup");
        let backup_conn = Connection::open(backup).unwrap();
        assert_eq!(get_version(&backup_conn).unwrap(), 8);
        assert_eq!(
            row_count(&backup_conn, "operation_dispatch_meta").unwrap(),
            0
        );
        assert_eq!(
            row_count(&backup_conn, "operation_dispatch_legacy").unwrap(),
            0
        );
        assert_eq!(
            backup_conn
                .query_row(
                    "SELECT outcome_json FROM operations WHERE id=?1",
                    [operation_id],
                    |row| row.get::<_, String>(0)
                )
                .unwrap(),
            r#"{"rejected":{"code":"fixture","message":"preserved"}}"#
        );
        assert_eq!(
            backup_conn
                .query_row(
                    "SELECT before_json || ':' || after_json FROM operation_changes
                     WHERE operation_id=?1 AND ordinal=0",
                    [operation_id],
                    |row| row.get::<_, String>(0)
                )
                .unwrap(),
            "before-backup:after-backup"
        );
    }

    #[test]
    fn startup_backs_up_a_missing_recovery_index_before_schema_recreates_it() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("missing-ledger-index.db");
        {
            let mut conn = Connection::open(&path).unwrap();
            conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
            conn.execute_batch(SCHEMA_SQL).unwrap();
            for version in 2..=8 {
                run_migration(&conn, version).unwrap();
            }
            run_migration(&conn, 9).unwrap();
            conn.execute("DROP INDEX idx_operation_dispatches_recovery", [])
                .unwrap();
        }

        let db = Database::new(path.clone()).unwrap();
        let conn = db.get().unwrap();
        assert!(schema_object_exists(&conn, "index", "idx_operation_dispatches_recovery").unwrap());
        drop(conn);
        drop(db);

        let backup = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|candidate| {
                candidate
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("missing-ledger-index.db.bak-v9-")
            })
            .expect("pre-initialization backup");
        let backup_conn = Connection::open(backup).unwrap();
        assert!(
            !schema_object_exists(&backup_conn, "index", "idx_operation_dispatches_recovery")
                .unwrap()
        );
        assert_eq!(
            backup_conn
                .query_row(
                    "SELECT installed_schema FROM operation_dispatch_meta WHERE singleton=1",
                    [],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
            9
        );
    }

    #[test]
    fn schema9_rejects_wrong_index_table_checks_foreign_key_and_meta_rows() {
        fn valid_schema9() -> Connection {
            schema9_connection()
        }

        let wrong_index = valid_schema9();
        wrong_index
            .execute_batch(
                "DROP INDEX idx_operation_dispatches_recovery;
                 CREATE INDEX idx_operation_dispatches_recovery
                 ON operation_dispatches(project_id, created_at);",
            )
            .unwrap();
        assert!(requires_compatibility_mutation(&wrong_index)
            .unwrap_err()
            .to_string()
            .contains("incompatible schema"));

        let missing_check = valid_schema9();
        missing_check
            .execute_batch(
                "DROP INDEX idx_operation_dispatches_recovery;
                 DROP TABLE operation_dispatches;
                 CREATE TABLE operation_dispatches (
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
                           (state = 'completed' AND completed_at IS NOT NULL))
                 );",
            )
            .unwrap();
        assert!(requires_compatibility_mutation(&missing_check)
            .unwrap_err()
            .to_string()
            .contains("operation_dispatches has an incompatible schema"));

        let wrong_fk = valid_schema9();
        wrong_fk
            .execute_batch(
                "DROP TABLE operation_dispatch_legacy;
                 CREATE TABLE operation_dispatch_legacy (
                    operation_id TEXT PRIMARY KEY,
                    FOREIGN KEY (operation_id) REFERENCES operations(id) ON DELETE RESTRICT
                 );",
            )
            .unwrap();
        assert!(requires_compatibility_mutation(&wrong_fk)
            .unwrap_err()
            .to_string()
            .contains("operation_dispatch_legacy has an incompatible schema"));

        let wrong_meta = valid_schema9();
        wrong_meta
            .execute_batch(
                "PRAGMA ignore_check_constraints = ON;
                 UPDATE operation_dispatch_meta SET installed_schema=8;
                 INSERT INTO operation_dispatch_meta(singleton,installed_schema) VALUES(2,9);
                 PRAGMA ignore_check_constraints = OFF;",
            )
            .unwrap();
        let error = requires_compatibility_mutation(&wrong_meta)
            .unwrap_err()
            .to_string();
        assert!(error.contains("missing, duplicate, or invalid"), "{error}");
    }

    #[test]
    fn migration_2_adds_staged_when_missing() {
        let db = Database::in_memory().unwrap();
        let mut conn = db.get().unwrap();
        conn.execute_batch("ALTER TABLE segments DROP COLUMN staged;")
            .unwrap();
        assert!(!column_exists(&conn, "segments", "staged").unwrap());

        migrate(&mut conn).unwrap();

        assert!(column_exists(&conn, "segments", "staged").unwrap());
    }

    #[test]
    fn malformed_historical_schema_rolls_back_without_advancing_version() {
        // A missing table is recreated by convergence now, so the malformed
        // shape is a segments table that exists without its required columns:
        // the ones convergence can add it adds, the index over file_id then
        // fails, and everything rolls back.
        let db = Database::in_memory().unwrap();
        let mut conn = db.get().unwrap();
        conn.execute_batch(
            "DROP TABLE segments;
             CREATE TABLE segments (id TEXT PRIMARY KEY);
             DELETE FROM schema_version WHERE version >= 2;",
        )
        .unwrap();
        let error = migrate(&mut conn).unwrap_err();
        assert!(matches!(error, MigrationError::Sqlite(_)));
        assert_eq!(get_version(&conn).unwrap(), 1);
        assert!(!column_exists(&conn, "segments", "staged").unwrap());
    }

    #[test]
    fn later_migration_failure_rolls_back_an_earlier_ddl_and_compatibility_repair() {
        let db = Database::in_memory().unwrap();
        let mut conn = db.get().unwrap();
        conn.execute_batch(
            "DROP TABLE rework_requests;
             DROP TABLE character_card_revisions;
             DROP TABLE character_cards;
             ALTER TABLE segments DROP COLUMN staged;
             ALTER TABLE restore_journal DROP COLUMN publish_path;
             ALTER TABLE restore_journal DROP COLUMN publish_state;
             DELETE FROM schema_version WHERE version >= 2;
             CREATE TABLE character_cards (id TEXT PRIMARY KEY);",
        )
        .unwrap();
        assert!(!column_exists(&conn, "segments", "staged").unwrap());
        assert!(!column_exists(&conn, "restore_journal", "publish_path").unwrap());

        let error = migrate(&mut conn).unwrap_err();
        assert!(matches!(error, MigrationError::Sqlite(_)));
        assert_eq!(get_version(&conn).unwrap(), 1);
        assert!(!column_exists(&conn, "segments", "staged").unwrap());
        assert!(!column_exists(&conn, "restore_journal", "publish_path").unwrap());
        // The pre-existing conflicting object is unchanged; no partial v3
        // objects were created by the failed operation.
        assert!(table_exists(&conn, "character_cards").unwrap());
        assert!(!table_exists(&conn, "character_card_revisions").unwrap());
    }

    #[test]
    fn migration_3_creates_character_card_tables_on_an_older_database() {
        let db = Database::in_memory().unwrap();
        let mut conn = db.get().unwrap();
        conn.execute_batch(
            "DROP TABLE rework_requests;
             DROP TABLE character_card_revisions;
             DROP TABLE character_cards;
             DELETE FROM schema_version WHERE version >= 3;",
        )
        .unwrap();
        assert!(!table_exists(&conn, "character_cards").unwrap());

        migrate(&mut conn).unwrap();

        assert!(table_exists(&conn, "character_cards").unwrap());
        assert!(table_exists(&conn, "character_card_revisions").unwrap());
        assert!(table_exists(&conn, "rework_requests").unwrap());
    }

    #[test]
    fn migrate_is_idempotent() {
        let db = Database::in_memory().unwrap();
        let mut conn = db.get().unwrap();

        migrate(&mut conn).unwrap();
        migrate(&mut conn).unwrap();

        assert_eq!(get_version(&conn).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn file_migration_creates_a_versioned_backup_with_surviving_data() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("housecat.db");
        let db = Database::new(path.clone()).unwrap();
        let conn = db.get().unwrap();
        conn.execute(
            "INSERT INTO app_settings (key, value) VALUES ('sentinel', 'keep')",
            [],
        )
        .unwrap();
        conn.execute_batch(
            "DELETE FROM schema_version WHERE version >= 2;
             DELETE FROM operation_dispatch_meta;",
        )
        .unwrap();
        drop(conn);
        drop(db);

        let db = Database::new(path.clone()).unwrap();
        let mut conn = db.get().unwrap();
        migrate_with_backup(&mut conn, &path).unwrap();

        let backup = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("housecat.db.bak-v1-")
            })
            .unwrap();
        let backup_conn = Connection::open(backup).unwrap();
        let value: String = backup_conn
            .query_row(
                "SELECT value FROM app_settings WHERE key='sentinel'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(value, "keep");
        assert_eq!(get_version(&conn).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn v2_fixture_migration_creates_v2_backup() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("housecat.db");
        // This is a real on-disk v2 shape, rather than a modern database with
        // its version number edited after construction.
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch(include_str!("../../tests/fixtures/historical_v2.sql"))
            .unwrap();
        drop(raw);
        let db = Database::new(path.clone()).unwrap();
        let conn = db.get().unwrap();
        drop(conn);
        drop(db);

        let db = Database::new(path.clone()).unwrap();
        let mut conn = db.get().unwrap();
        migrate_with_backup(&mut conn, &path).unwrap();

        let backup = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("housecat.db.bak-v2-")
            })
            .unwrap();
        let backup_conn = Connection::open(backup).unwrap();
        let value: String = backup_conn
            .query_row(
                "SELECT value FROM app_settings WHERE key='historical-sentinel'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(value, "keep-v2");
        let target: String = conn
            .query_row(
                "SELECT target FROM segments WHERE id='segment-v2'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(target, "さようなら");
        assert_eq!(
            conn.query_row(
                "SELECT target FROM translation_units WHERE id='tu-v2'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            "さようなら"
        );
        assert_eq!(
            conn.query_row(
                "SELECT target_term FROM glossary_entries WHERE id='entry-v2'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            "犬"
        );
        assert_eq!(
            conn.query_row(
                "SELECT priority FROM project_tm_links WHERE project_id='project-v2'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            1
        );
        assert_eq!(
            conn.query_row("SELECT model FROM mt_configs WHERE id='mt-v2'", [], |r| {
                r.get::<_, String>(0)
            })
            .unwrap(),
            "legacy-model-v2"
        );
        assert_eq!(
            conn.query_row(
                "SELECT name FROM voice_profiles WHERE id='voice-v2'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            "Legacy voice v2"
        );
        assert_eq!(
            conn.query_row(
                "SELECT max_examples FROM style_references WHERE id='style-v2'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            6
        );
    }

    #[test]
    fn raw_v3_legacy_fixture_is_backed_up_before_character_card_repair() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("legacy-v3.db");
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch(include_str!(
            "../../tests/fixtures/historical_v3_legacy_cards.sql"
        ))
        .unwrap();
        // An authentic v3 database, not whatever is current today.
        assert_eq!(get_version(&raw).unwrap(), 3);
        assert!(requires_legacy_character_card_repair(&raw).unwrap());
        drop(raw);

        let db = Database::new(path.clone()).unwrap();
        let mut conn = db.get().unwrap();
        assert_eq!(get_version(&conn).unwrap(), SCHEMA_VERSION);
        assert!(column_exists(&conn, "character_cards", "data").unwrap());
        assert_eq!(
            conn.query_row(
                "SELECT data FROM character_cards WHERE id='card-v3'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            r#"{"name":"Hero","description":"calm and precise","voice_profile":"calm and precise"}"#
        );

        // The startup repair has already run. A second migration entry point
        // must observe the canonical shape rather than create a duplicate.
        migrate_with_backup(&mut conn, &path).unwrap();
        drop(conn);
        drop(db);

        let snapshots: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|candidate| {
                candidate
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("legacy-v3.db.bak-v3-")
            })
            .collect();
        assert_eq!(
            snapshots.len(),
            1,
            "startup should create one durable v3 snapshot"
        );

        let original = Connection::open(&snapshots[0]).unwrap();
        // The snapshot preserves the database as it was before repair: v3, and
        // still carrying the pre-repair card shape asserted just below.
        assert_eq!(get_version(&original).unwrap(), 3);
        assert!(!column_exists(&original, "character_cards", "project_id").unwrap());
        assert!(column_exists(&original, "character_cards", "voice_profile").unwrap());
        assert!(!column_exists(&original, "character_cards", "data").unwrap());
        assert_eq!(
            original
                .query_row(
                    "SELECT voice_profile FROM character_cards WHERE id='card-v3'",
                    [],
                    |r| r.get::<_, String>(0),
                )
                .unwrap(),
            "calm and precise"
        );
        assert_eq!(
            original
                .query_row(
                    "SELECT value FROM app_settings WHERE key='legacy-v3-sentinel'",
                    [],
                    |r| r.get::<_, String>(0),
                )
                .unwrap(),
            "untouched"
        );
        assert_eq!(
            original
                .query_row(
                    "SELECT COUNT(*) FROM project_character_cards WHERE project_id='project-v3' AND character_card_id='card-v3'",
                    [],
                    |r| r.get::<_, i32>(0),
                )
                .unwrap(),
            1
        );
    }

    #[test]
    fn canonical_v3_fixture_is_backed_up_before_compatibility_tables_are_created() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("canonical-v3.db");
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch(include_str!("../../tests/fixtures/canonical_v3_cards.sql"))
            .unwrap();
        // An authentic v3 database, not whatever is current today.
        assert_eq!(get_version(&raw).unwrap(), 3);
        assert!(!requires_legacy_character_card_repair(&raw).unwrap());
        drop(raw);

        let db = Database::new(path.clone()).unwrap();
        let mut conn = db.get().unwrap();
        migrate_with_backup(&mut conn, &path).unwrap();
        drop(conn);
        drop(db);

        assert!(fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .any(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("canonical-v3.db.bak-v3-")
            }));
    }

    #[test]
    fn migration_6_brings_a_v3_database_to_the_voice_model() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("voice-upgrade.db");
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch(include_str!("../../tests/fixtures/canonical_v3_cards.sql"))
            .unwrap();
        assert_eq!(get_version(&raw).unwrap(), 3);
        drop(raw);

        let db = Database::new(path.clone()).unwrap();
        let conn = db.get().unwrap();
        assert_eq!(get_version(&conn).unwrap(), SCHEMA_VERSION);

        for table in [
            "characters",
            "character_phases",
            "character_aliases",
            "project_characters",
            "character_phase_boundaries",
        ] {
            assert!(table_exists(&conn, table).unwrap(), "missing table {table}");
        }
        for (table, column) in [
            ("segments", "speaker_raw"),
            ("segments", "speaker_id"),
            ("segments", "speaker_source"),
            ("segments", "phase_id"),
            ("segments", "phase_source"),
            ("translation_units", "voice_character_key"),
            ("translation_units", "voice_phase_key"),
        ] {
            assert!(
                column_exists(&conn, table, column).unwrap(),
                "missing {table}.{column}"
            );
        }

        // The card tables master already had are untouched by the voice model.
        assert!(table_exists(&conn, "character_cards").unwrap());
        assert!(column_exists(&conn, "character_cards", "project_id").unwrap());
    }

    #[test]
    fn migration_6_is_idempotent_over_a_database_already_at_the_voice_model() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("voice-idempotent.db");
        let db = Database::new(path.clone()).unwrap();
        drop(db);

        // Re-opening runs the ladder again; the guarded ALTERs must not fail.
        let db = Database::new(path).unwrap();
        let conn = db.get().unwrap();
        assert_eq!(get_version(&conn).unwrap(), SCHEMA_VERSION);
        assert!(column_exists(&conn, "segments", "speaker_id").unwrap());
    }

    #[test]
    fn parser_metadata_repair_is_backed_up_before_startup_mutation() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("parser-metadata.db");
        let db = Database::new(path.clone()).unwrap();
        {
            let conn = db.get().unwrap();
            conn.execute_batch("ALTER TABLE project_files DROP COLUMN metadata;")
                .unwrap();
            conn.execute_batch(
                "DELETE FROM schema_version;
                 INSERT INTO schema_version(version) VALUES (3);
                 DELETE FROM operation_dispatch_meta;",
            )
            .unwrap();
        }
        drop(db);

        let raw = Connection::open(&path).unwrap();
        assert!(requires_parser_metadata_column(&raw).unwrap());
        assert!(requires_compatibility_mutation(&raw).unwrap());
        drop(raw);

        let db = Database::new(path.clone()).unwrap();
        let conn = db.get().unwrap();
        assert!(column_exists(&conn, "project_files", "metadata").unwrap());
        drop(conn);
        drop(db);

        let snapshots: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|candidate| {
                candidate
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("parser-metadata.db.bak-v3-")
            })
            .collect();
        assert_eq!(snapshots.len(), 1);
    }

    #[test]
    fn migration_refuses_to_run_when_backup_destination_cannot_be_written() {
        let db = Database::in_memory().unwrap();
        let mut conn = db.get().unwrap();
        let dir = tempdir().unwrap();
        let blocker = dir.path().join("not-a-directory");
        std::fs::write(&blocker, b"x").unwrap();
        let destination = blocker.join("housecat.db");
        let error = migrate_with_backup(&mut conn, &destination).unwrap_err();
        assert!(matches!(error, MigrationError::Backup(_)));
        assert_eq!(get_version(&conn).unwrap(), 1);
    }

    #[test]
    fn retention_parser_requires_the_entire_owned_basename() {
        let prefix = "housecat.db.bak-v";
        assert!(is_owned_backup_name("housecat.db.bak-v2-123-4", prefix));
        assert!(!is_owned_backup_name(
            "housecat.db.bak-v2-123-notes",
            prefix
        ));
        assert!(!is_owned_backup_name(
            "housecat.db.bak-v2-123-4-notes",
            prefix
        ));
    }

    #[test]
    fn raw_v1_fixture_is_backed_up_before_schema_initialization_and_survives() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("legacy-v1.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(include_str!("../../tests/fixtures/historical_v1.sql"))
            .unwrap();
        drop(conn);
        let db = Database::new(path.clone()).unwrap();
        let mut migrated = db.get().unwrap();
        migrate_with_backup(&mut migrated, &path).unwrap();
        assert_eq!(get_version(&migrated).unwrap(), SCHEMA_VERSION);
        let target: String = migrated
            .query_row(
                "SELECT target FROM segments WHERE id='segment-v1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(target, "こんにちは");
        let checks: (String, String, String, i64, i64, String) = migrated
            .query_row("SELECT tm.name,tu.target,ge.target_term,pl.priority,pgl.priority,mt.model FROM translation_memories tm JOIN translation_units tu ON tu.tm_id=tm.id JOIN glossary_entries ge ON ge.id='entry-v1' JOIN project_tm_links pl ON pl.tm_id=tm.id JOIN project_glossary_links pgl ON pgl.glossary_id=ge.glossary_id JOIN mt_configs mt ON mt.id='mt-v1' WHERE tm.id='tm-v1'", [], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?)))
            .unwrap();
        assert_eq!(
            checks,
            (
                "Legacy TM".into(),
                "こんにちは".into(),
                "猫".into(),
                2,
                3,
                "legacy-model".into()
            )
        );
        assert_eq!(
            migrated
                .query_row(
                    "SELECT name FROM voice_profiles WHERE id='voice-v1'",
                    [],
                    |r| r.get::<_, String>(0)
                )
                .unwrap(),
            "Legacy voice"
        );
        assert_eq!(
            migrated
                .query_row(
                    "SELECT max_examples FROM style_references WHERE id='style-v1'",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
            7
        );
        assert!(fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .any(|entry| entry
                .file_name()
                .to_string_lossy()
                .starts_with("legacy-v1.db.bak-v1-")));
    }

    #[test]
    fn database_startup_repairs_file_backed_v4_cards_and_is_idempotent() {
        let path = std::env::temp_dir().join(format!(
            "housecat-v4-{}.db",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch("CREATE TABLE schema_version(version INTEGER PRIMARY KEY);
            INSERT INTO schema_version VALUES (4);
            CREATE TABLE clients(id TEXT PRIMARY KEY, name TEXT NOT NULL);
            CREATE TABLE projects(id TEXT PRIMARY KEY, name TEXT NOT NULL, source_lang TEXT NOT NULL, target_lang TEXT NOT NULL, path TEXT NOT NULL, settings TEXT NOT NULL, stats TEXT NOT NULL DEFAULT '{}', client_id TEXT);
            INSERT INTO projects (id,name,source_lang,target_lang,path,settings,stats,client_id) VALUES ('p1','One','en','ja','/one','{}','{}',NULL);
            INSERT INTO projects (id,name,source_lang,target_lang,path,settings,stats,client_id) VALUES ('p2','Two','en','ja','/two','{}','{}',NULL);
            CREATE TABLE character_cards(id TEXT PRIMARY KEY, name TEXT NOT NULL, voice_profile TEXT NOT NULL, created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
            INSERT INTO character_cards VALUES ('c1','Hero','calm, precise','2020-01-01','2020-02-02');
            CREATE TABLE project_character_cards(project_id TEXT NOT NULL, character_card_id TEXT NOT NULL, PRIMARY KEY(project_id, character_card_id), FOREIGN KEY(project_id) REFERENCES projects(id), FOREIGN KEY(character_card_id) REFERENCES character_cards(id));
            INSERT INTO project_character_cards VALUES ('p1','c1');
            INSERT INTO project_character_cards VALUES ('p2','c1');
            CREATE TABLE segment_revisions(id TEXT PRIMARY KEY, character_card_id TEXT NOT NULL, body TEXT NOT NULL, FOREIGN KEY(character_card_id) REFERENCES character_cards(id));
            INSERT INTO segment_revisions VALUES ('sr1','c1','old translation');").unwrap();
        drop(conn);

        let db = Database::new(path.clone()).unwrap();
        let check = db.get().unwrap();
        assert!(column_exists(&check, "character_cards", "data").unwrap());
        assert_eq!(
            check
                .query_row("SELECT data FROM character_cards WHERE id='c1'", [], |r| {
                    r.get::<_, String>(0)
                })
                .unwrap(),
            r#"{"name":"Hero","description":"calm, precise","voice_profile":"calm, precise"}"#
        );
        assert_eq!(check.query_row("SELECT COUNT(*) FROM project_character_cards_legacy WHERE character_card_id='c1'", [], |r| r.get::<_, i32>(0)).unwrap(), 2);
        assert_eq!(
            check
                .query_row(
                    "SELECT COUNT(*) FROM project_character_cards WHERE character_card_id='c1'",
                    [],
                    |r| r.get::<_, i32>(0)
                )
                .unwrap(),
            2
        );
        assert_eq!(
            check
                .query_row(
                    "SELECT body FROM segment_revisions WHERE id='sr1'",
                    [],
                    |r| r.get::<_, String>(0)
                )
                .unwrap(),
            "old translation"
        );
        assert_eq!(
            check
                .query_row("PRAGMA foreign_key_check", [], |r| r.get::<_, String>(0))
                .optional()
                .unwrap(),
            None
        );
        assert!(
            check
                .query_row(
                    "SELECT COUNT(*) FROM pragma_foreign_key_list('project_character_cards')",
                    [],
                    |r| r.get::<_, i32>(0)
                )
                .unwrap()
                >= 2
        );
        assert_eq!(
            check
                .query_row(
                    "SELECT created_at || ':' || modified_at FROM character_cards WHERE id='c1'",
                    [],
                    |r| r.get::<_, String>(0)
                )
                .unwrap(),
            "2020-01-01:2020-02-02"
        );
        assert_eq!(
            check
                .query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))
                .unwrap(),
            "ok"
        );
        drop(check);
        drop(db);
        let snapshot = fs::read_dir(std::env::temp_dir())
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|candidate| {
                candidate
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with(&format!(
                        "{}.bak-v4-",
                        path.file_name().unwrap().to_string_lossy()
                    ))
            })
            .expect("startup must leave a v4 snapshot");
        let original = Connection::open(snapshot).unwrap();
        assert_eq!(get_version(&original).unwrap(), 4);
        assert!(original
            .query_row(
                "SELECT sql FROM sqlite_master WHERE name='character_cards'",
                [],
                |r| { r.get::<_, String>(0) }
            )
            .unwrap()
            .contains("voice_profile"));
        assert_eq!(
            original
                .query_row("SELECT COUNT(*) FROM project_character_cards", [], |r| {
                    r.get::<_, i32>(0)
                })
                .unwrap(),
            2
        );
        assert_eq!(
            original
                .query_row(
                    "SELECT body FROM segment_revisions WHERE id='sr1'",
                    [],
                    |r| { r.get::<_, String>(0) }
                )
                .unwrap(),
            "old translation"
        );
        let normalized = Connection::open(&path).unwrap();
        normalized
            .execute_batch("DROP TABLE project_character_cards;")
            .unwrap();
        drop(normalized);
        let db2 = Database::new(path.clone()).unwrap();
        assert_eq!(
            db2.get()
                .unwrap()
                .query_row("SELECT COUNT(*) FROM character_cards", [], |r| r
                    .get::<_, i32>(0))
                .unwrap(),
            1
        );
        assert_eq!(
            db2.get()
                .unwrap()
                .query_row("SELECT COUNT(*) FROM project_character_cards", [], |r| r
                    .get::<_, i32>(0))
                .unwrap(),
            2
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn legacy_relation_copy_failure_rolls_back_and_retries_cleanly() {
        let db = Database::in_memory().unwrap();
        let mut conn = db.get().unwrap();
        conn.execute_batch("INSERT INTO projects (id,name,source_lang,target_lang,path,settings,stats) VALUES ('p','P','en','ja','/p','{}','{}');
            INSERT INTO character_cards (id,project_id,name,data) VALUES ('c','p','C','{}');
            DROP TABLE project_character_cards;
            CREATE TABLE project_character_cards_legacy(project_id TEXT, character_card_id TEXT);
            INSERT INTO project_character_cards_legacy VALUES ('missing-project','c');").unwrap();

        assert!(repair_legacy_character_cards(&mut conn).is_err());
        assert!(!table_exists(&conn, "project_character_cards").unwrap());
        conn.execute(
            "DELETE FROM project_character_cards_legacy WHERE project_id = 'missing-project'",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO project_character_cards_legacy VALUES ('p','c')",
            [],
        )
        .unwrap();
        repair_legacy_character_cards(&mut conn).unwrap();
        assert_eq!(
            conn.query_row("SELECT COUNT(*) FROM project_character_cards", [], |r| r
                .get::<_, i32>(0))
                .unwrap(),
            1
        );
    }

    /// A database from before the voice model: its `segments` predates the
    /// ladder columns, so `SCHEMA_SQL`'s `CREATE TABLE IF NOT EXISTS` leaves
    /// it alone and only the migrations can add them.
    fn write_pre_voice_tables(conn: &Connection) {
        conn.execute_batch(
            "CREATE TABLE projects(id TEXT PRIMARY KEY, name TEXT NOT NULL, source_lang TEXT NOT NULL, target_lang TEXT NOT NULL, created_at TEXT NOT NULL, modified_at TEXT NOT NULL, path TEXT NOT NULL, settings TEXT NOT NULL, stats TEXT NOT NULL DEFAULT '{}', client_id TEXT);
             INSERT INTO projects VALUES ('p','Project','en','ja','2020','2020','/tmp/p','{}','{}',NULL);
             CREATE TABLE segments(
                 id TEXT PRIMARY KEY,
                 file_id TEXT NOT NULL,
                 project_id TEXT NOT NULL,
                 idx INTEGER NOT NULL,
                 source TEXT NOT NULL,
                 target TEXT NOT NULL DEFAULT '',
                 status TEXT NOT NULL DEFAULT 'draft',
                 locked INTEGER NOT NULL DEFAULT 0,
                 staged INTEGER NOT NULL DEFAULT 0,
                 match_info TEXT,
                 notes TEXT,
                 metadata TEXT,
                 created_at TEXT NOT NULL DEFAULT '2020',
                 modified_at TEXT NOT NULL DEFAULT '2020',
                 modified_by TEXT
             );
             INSERT INTO segments(id,file_id,project_id,idx,source,target)
                 VALUES ('s','f','p',0,'hello','こんにちは');",
        )
        .unwrap();
    }

    /// The columns the numbered ladder used to add to pre-existing tables
    /// (v6 speaker/phase and voice keys, v8 edit_revision); convergence now
    /// derives them from SCHEMA_SQL, and this keeps asserting they arrive.
    const HISTORICAL_LADDER_COLUMNS: &[(&str, &str)] = &[
        ("segments", "speaker_raw"),
        ("segments", "speaker_id"),
        ("segments", "speaker_source"),
        ("segments", "phase_id"),
        ("segments", "phase_source"),
        ("translation_units", "voice_character_key"),
        ("translation_units", "voice_phase_key"),
        ("segments", "edit_revision"),
    ];

    fn assert_ladder_columns_present(conn: &Connection) {
        for (table, column) in HISTORICAL_LADDER_COLUMNS {
            assert!(
                column_exists(conn, table, column).unwrap(),
                "{table}.{column} missing after opening the database"
            );
        }
    }

    #[test]
    fn legacy_card_repair_leaves_the_rest_of_the_ladder_to_run() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("lineage-v5.db");
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch(
            "PRAGMA foreign_keys=ON;
             CREATE TABLE schema_version(version INTEGER PRIMARY KEY);
             INSERT INTO schema_version VALUES (5);",
        )
        .unwrap();
        write_pre_voice_tables(&raw);
        // The current card layout plus the legacy relation: the shape that
        // sends `repair_legacy_character_cards` down its normalizing path.
        raw.execute_batch(
            "CREATE TABLE character_cards(id TEXT PRIMARY KEY, name TEXT NOT NULL, voice_profile TEXT NOT NULL, created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
             INSERT INTO character_cards VALUES ('c','Hero','calm','2020','2021');
             CREATE TABLE project_character_cards(project_id TEXT NOT NULL, character_card_id TEXT NOT NULL, PRIMARY KEY(project_id,character_card_id), FOREIGN KEY(project_id) REFERENCES projects(id), FOREIGN KEY(character_card_id) REFERENCES character_cards(id));
             INSERT INTO project_character_cards VALUES ('p','c');",
        )
        .unwrap();
        drop(raw);

        let db = Database::new(path).unwrap();
        let conn = db.get().unwrap();
        assert_eq!(get_version(&conn).unwrap(), SCHEMA_VERSION);
        // Repair settles on the lineage top and the ladder walks on from
        // there, so every later rung is recorded rather than assumed.
        for version in (*LEGACY_CARD_LINEAGE_VERSIONS.end() + 1)..=SCHEMA_VERSION {
            assert_eq!(
                conn.query_row(
                    "SELECT COUNT(*) FROM schema_version WHERE version = ?",
                    [version],
                    |r| r.get::<_, i32>(0)
                )
                .unwrap(),
                1,
                "migration {version} was skipped"
            );
        }
        assert_ladder_columns_present(&conn);
        // The pre-existing rows survive, with the new columns null.
        assert_eq!(
            conn.query_row(
                "SELECT COUNT(*) FROM segments WHERE speaker_id IS NULL",
                [],
                |r| r.get::<_, i32>(0)
            )
            .unwrap(),
            1
        );
    }

    #[test]
    fn a_version8_stamp_past_the_ladder_is_repaired_on_open() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("overstamped.db");
        let raw = Connection::open(&path).unwrap();
        // A pre-v9 build can have the operation rung recorded while missing
        // additive columns from older rungs. It remains safely classifiable
        // because migration 9 has not yet published dispatch provenance.
        raw.execute_batch(
            "PRAGMA foreign_keys=ON;
             CREATE TABLE schema_version(version INTEGER PRIMARY KEY);",
        )
        .unwrap();
        raw.execute("INSERT INTO schema_version VALUES (?)", [8])
            .unwrap();
        write_pre_voice_tables(&raw);
        drop(raw);

        let db = Database::new(path).unwrap();
        let conn = db.get().unwrap();
        assert_eq!(get_version(&conn).unwrap(), SCHEMA_VERSION);
        assert_ladder_columns_present(&conn);
        assert_eq!(
            conn.query_row("SELECT edit_revision FROM segments WHERE id='s'", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }

    #[test]
    fn file_backed_v5_repair_snapshots_original_and_is_idempotent() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("legacy-v5.db");
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch("PRAGMA foreign_keys=ON;
            CREATE TABLE schema_version(version INTEGER PRIMARY KEY); INSERT INTO schema_version VALUES (5);
            CREATE TABLE projects(id TEXT PRIMARY KEY, name TEXT NOT NULL, source_lang TEXT NOT NULL, target_lang TEXT NOT NULL, created_at TEXT NOT NULL, modified_at TEXT NOT NULL, path TEXT NOT NULL, settings TEXT NOT NULL, stats TEXT NOT NULL DEFAULT '{}', client_id TEXT);
            INSERT INTO projects VALUES ('p','Project','en','ja','2020','2020','/tmp/p','{}','{}',NULL);
            CREATE TABLE character_cards(id TEXT PRIMARY KEY, name TEXT NOT NULL, voice_profile TEXT NOT NULL, created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
            INSERT INTO character_cards VALUES ('c','Hero','calm','2020','2021');
            INSERT INTO character_cards VALUES ('orphan','Unassigned','unknown','2020','2021');
            CREATE TABLE project_character_cards(project_id TEXT NOT NULL, character_card_id TEXT NOT NULL, PRIMARY KEY(project_id,character_card_id), FOREIGN KEY(project_id) REFERENCES projects(id), FOREIGN KEY(character_card_id) REFERENCES character_cards(id));
            INSERT INTO project_character_cards VALUES ('p','c');").unwrap();
        drop(raw);
        let db = Database::new(path.clone()).unwrap();
        let conn = db.get().unwrap();
        assert_eq!(get_version(&conn).unwrap(), SCHEMA_VERSION);
        assert_eq!(
            conn.query_row("SELECT data FROM character_cards WHERE id='c'", [], |r| {
                r.get::<_, String>(0)
            })
            .unwrap(),
            r#"{"name":"Hero","description":"calm","voice_profile":"calm"}"#
        );
        drop(conn);
        drop(db);
        let snapshot = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.path())
            .find(|p| {
                p.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("legacy-v5.db.bak-v5-")
            })
            .unwrap();
        let original = Connection::open(snapshot).unwrap();
        assert_eq!(get_version(&original).unwrap(), 5);
        assert_eq!(
            original
                .query_row(
                    "SELECT voice_profile FROM character_cards WHERE id='c'",
                    [],
                    |r| r.get::<_, String>(0)
                )
                .unwrap(),
            "calm"
        );
        let db2 = Database::new(path).unwrap();
        let check = db2.get().unwrap();
        assert_eq!(
            check
                .query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))
                .unwrap(),
            "ok"
        );
        assert_eq!(
            check
                .query_row("SELECT COUNT(*) FROM project_character_cards", [], |r| r
                    .get::<_, i32>(0))
                .unwrap(),
            2
        );
        let orphan_owner: String = check
            .query_row(
                "SELECT project_id FROM character_cards WHERE id='orphan'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(!orphan_owner.is_empty());
        assert_eq!(
            check
                .query_row(
                    "SELECT COUNT(*) FROM projects WHERE id=?1",
                    [&orphan_owner],
                    |r| { r.get::<_, i32>(0) }
                )
                .unwrap(),
            1
        );
    }

    #[test]
    fn current_layout_v5_with_archived_links_is_reconstructed_atomically() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("current-layout-v5.db");
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch(
            "PRAGMA foreign_keys=ON;
             CREATE TABLE schema_version(version INTEGER PRIMARY KEY);
             INSERT INTO schema_version VALUES (5);
             CREATE TABLE projects(
                 id TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 source_lang TEXT NOT NULL,
                 target_lang TEXT NOT NULL,
                 created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
                 modified_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
                 path TEXT NOT NULL,
                 settings TEXT NOT NULL,
                 stats TEXT NOT NULL DEFAULT '{}',
                 client_id TEXT,
                 FOREIGN KEY(client_id) REFERENCES clients(id) ON DELETE SET NULL
             );
             CREATE TABLE clients(id TEXT PRIMARY KEY, name TEXT NOT NULL);
             INSERT INTO projects(id,name,source_lang,target_lang,path,settings,stats)
                 VALUES ('p','Project','en','ja','/p','{}','{}');
             CREATE TABLE character_cards(
                 id TEXT PRIMARY KEY,
                 project_id TEXT NOT NULL,
                 name TEXT NOT NULL,
                 data TEXT NOT NULL,
                 avatar_path TEXT,
                 revision INTEGER NOT NULL DEFAULT 1,
                 created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
                 modified_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
                 FOREIGN KEY(project_id) REFERENCES projects(id) ON DELETE CASCADE
             );
             INSERT INTO character_cards(id,project_id,name,data) VALUES ('c','p','Hero','{}');
             CREATE TABLE project_character_cards_legacy(
                 project_id TEXT NOT NULL,
                 character_card_id TEXT NOT NULL,
                 PRIMARY KEY(project_id,character_card_id),
                 FOREIGN KEY(project_id) REFERENCES projects(id) ON DELETE CASCADE,
                 FOREIGN KEY(character_card_id) REFERENCES character_cards(id) ON DELETE CASCADE
             );
             INSERT INTO project_character_cards_legacy VALUES ('p','c');",
        )
        .unwrap();
        drop(raw);

        let db = Database::new(path.clone()).unwrap();
        let conn = db.get().unwrap();
        assert_eq!(get_version(&conn).unwrap(), SCHEMA_VERSION);
        assert_eq!(
            conn.query_row(
                "SELECT COUNT(*) FROM project_character_cards WHERE project_id='p' AND character_card_id='c'",
                [],
                |r| r.get::<_, i32>(0),
            )
            .unwrap(),
            1
        );
        assert_eq!(
            conn.query_row("SELECT data FROM character_cards WHERE id='c'", [], |r| {
                r.get::<_, String>(0)
            })
            .unwrap(),
            "{}"
        );
        drop(conn);
        drop(db);

        let snapshot = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|candidate| {
                candidate
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("current-layout-v5.db.bak-v5-")
            })
            .expect("startup must leave a v5 snapshot");
        let original = Connection::open(snapshot).unwrap();
        assert_eq!(get_version(&original).unwrap(), 5);
        assert!(original
            .query_row(
                "SELECT sql FROM sqlite_master WHERE name='character_cards'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap()
            .contains("project_id"));
        assert_eq!(
            original
                .query_row(
                    "SELECT project_id || ':' || data FROM character_cards WHERE id='c'",
                    [],
                    |r| r.get::<_, String>(0),
                )
                .unwrap(),
            "p:{}"
        );
        assert_eq!(
            original
                .query_row(
                    "SELECT project_id || ':' || character_card_id FROM project_character_cards_legacy",
                    [],
                    |r| r.get::<_, String>(0),
                )
                .unwrap(),
            "p:c"
        );
    }

    #[test]
    fn v5_admission_rejects_extra_project_columns_without_mutation() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("malformed-project-v5.db");
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch(
            "PRAGMA foreign_keys=ON;
             CREATE TABLE schema_version(version INTEGER PRIMARY KEY);
             INSERT INTO schema_version VALUES (5);
             CREATE TABLE projects(
                 id TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 source_lang TEXT NOT NULL,
                 target_lang TEXT NOT NULL,
                 created_at TEXT NOT NULL,
                 modified_at TEXT NOT NULL,
                 path TEXT NOT NULL,
                 settings TEXT NOT NULL,
                 stats TEXT NOT NULL DEFAULT '{}',
                 client_id TEXT,
                 unknown_column TEXT
             );
             INSERT INTO projects(id,name,source_lang,target_lang,created_at,modified_at,path,settings,stats,client_id,unknown_column)
                 VALUES ('p','Project','en','ja','2020','2021','/p','{}','{}',NULL,'must-survive');
             CREATE TABLE character_cards(id TEXT PRIMARY KEY, name TEXT NOT NULL, voice_profile TEXT NOT NULL, created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
             INSERT INTO character_cards VALUES ('c','Hero','calm','2020','2021');
             CREATE TABLE project_character_cards(
                 project_id TEXT NOT NULL,
                 character_card_id TEXT NOT NULL,
                 PRIMARY KEY(project_id,character_card_id),
                 FOREIGN KEY(project_id) REFERENCES projects(id) ON DELETE CASCADE,
                 FOREIGN KEY(character_card_id) REFERENCES character_cards(id) ON DELETE CASCADE
             );
             INSERT INTO project_character_cards VALUES ('p','c');",
        )
        .unwrap();
        drop(raw);

        let error = match Database::new(path.clone()) {
            Ok(_) => panic!("malformed project schema was admitted"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("lineage"));
        let unchanged = Connection::open(path).unwrap();
        assert_eq!(get_version(&unchanged).unwrap(), 5);
        assert_eq!(
            unchanged
                .query_row(
                    "SELECT unknown_column FROM projects WHERE id='p'",
                    [],
                    |r| { r.get::<_, String>(0) }
                )
                .unwrap(),
            "must-survive"
        );
        assert!(!table_exists(&unchanged, "character_cards_legacy").unwrap());
        assert!(!table_exists(&unchanged, "project_character_cards_legacy").unwrap());
    }

    #[test]
    fn file_backed_v5_preserves_divergent_groups_cards_links_and_dependents() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("divergent-v5.db");
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch(
            "PRAGMA foreign_keys=ON;
             CREATE TABLE schema_version(version INTEGER PRIMARY KEY);
             INSERT INTO schema_version VALUES (5);
             CREATE TABLE clients(id TEXT PRIMARY KEY, name TEXT NOT NULL);
             CREATE TABLE projects(
                 id TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 source_lang TEXT NOT NULL,
                 target_lang TEXT NOT NULL,
                 created_at TEXT NOT NULL DEFAULT (datetime('now')),
                 modified_at TEXT NOT NULL DEFAULT (datetime('now')),
                 path TEXT NOT NULL,
                 settings TEXT NOT NULL,
                 stats TEXT NOT NULL DEFAULT '{}',
                  client_id TEXT,
                  FOREIGN KEY(client_id) REFERENCES clients(id) ON DELETE SET NULL
             );
             INSERT INTO projects VALUES
                 ('p1','One','en','ja','2020','2020','/one','{}','{}',NULL),
                 ('p2','Two','en','ja','2020','2020','/two','{}','{}',NULL);
             CREATE TABLE character_card_groups(
                 id TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 description TEXT,
                  created_at TEXT NOT NULL DEFAULT (datetime('now')),
                  updated_at TEXT NOT NULL DEFAULT (datetime('now'))
             );
             INSERT INTO character_card_groups VALUES ('g1','Heroes','retained','2020','2021');
             CREATE TABLE character_cards(
                 id TEXT PRIMARY KEY,
                 group_id TEXT,
                 name TEXT NOT NULL,
                 voice_profile TEXT NOT NULL,
                 vocabulary_notes TEXT,
                 example_segment_ids TEXT NOT NULL DEFAULT '[]',
                  created_at TEXT NOT NULL DEFAULT (datetime('now')),
                  updated_at TEXT NOT NULL DEFAULT (datetime('now')),
                 FOREIGN KEY(group_id) REFERENCES character_card_groups(id) ON DELETE SET NULL
             );
             INSERT INTO character_cards VALUES
                 ('c1','g1','Hero','calm','precise','[\"s1\"]','2020-01-01','2020-02-02'),
                 ('c2',NULL,'Villain','terse','dark','[]','2020-03-03','2020-04-04');
             CREATE TABLE project_character_cards(
                 project_id TEXT NOT NULL,
                 character_card_id TEXT NOT NULL,
                 PRIMARY KEY(project_id,character_card_id),
                 FOREIGN KEY(project_id) REFERENCES projects(id) ON DELETE CASCADE,
                 FOREIGN KEY(character_card_id) REFERENCES character_cards(id) ON DELETE CASCADE
             );
             INSERT INTO project_character_cards VALUES ('p1','c1');
             INSERT INTO project_character_cards VALUES ('p2','c1');
             INSERT INTO project_character_cards VALUES ('p2','c2');
             CREATE TABLE card_dependents(
                 id TEXT PRIMARY KEY,
                 character_card_id TEXT NOT NULL,
                 body TEXT NOT NULL,
                 FOREIGN KEY(character_card_id) REFERENCES character_cards(id) ON DELETE CASCADE
             );
             INSERT INTO card_dependents VALUES ('d1','c1','keep c1');
             INSERT INTO card_dependents VALUES ('d2','c2','keep c2');",
        )
        .unwrap();
        drop(raw);

        let db = Database::new(path.clone()).unwrap();
        let conn = db.get().unwrap();
        assert_eq!(get_version(&conn).unwrap(), SCHEMA_VERSION);
        assert_eq!(
            conn.query_row("SELECT COUNT(*) FROM character_cards_legacy", [], |r| {
                r.get::<_, i32>(0)
            })
            .unwrap(),
            2
        );
        let legacy_cards = conn
            .prepare(
                "SELECT id,group_id,name,voice_profile,vocabulary_notes,example_segment_ids,created_at,updated_at
                 FROM character_cards_legacy ORDER BY id",
            )
            .unwrap()
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, String>(7)?,
                ))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(
            legacy_cards,
            vec![
                (
                    "c1".into(),
                    Some("g1".into()),
                    "Hero".into(),
                    "calm".into(),
                    Some("precise".into()),
                    "[\"s1\"]".into(),
                    "2020-01-01".into(),
                    "2020-02-02".into(),
                ),
                (
                    "c2".into(),
                    None,
                    "Villain".into(),
                    "terse".into(),
                    Some("dark".into()),
                    "[]".into(),
                    "2020-03-03".into(),
                    "2020-04-04".into(),
                ),
            ]
        );
        assert_eq!(
            conn.query_row(
                "SELECT group_id || ':' || vocabulary_notes FROM character_cards_legacy WHERE id='c1'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
            "g1:precise"
        );
        assert_eq!(
            conn.query_row(
                "SELECT COUNT(*) FROM project_character_cards_legacy",
                [],
                |r| { r.get::<_, i32>(0) }
            )
            .unwrap(),
            3
        );
        assert_eq!(
            conn.query_row("SELECT COUNT(*) FROM project_character_cards", [], |r| {
                r.get::<_, i32>(0)
            })
            .unwrap(),
            3
        );
        let legacy_links = conn
            .prepare(
                "SELECT project_id,character_card_id FROM project_character_cards_legacy
                 ORDER BY project_id,character_card_id",
            )
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<Result<Vec<(String, String)>, _>>()
            .unwrap();
        assert_eq!(
            legacy_links,
            vec![
                ("p1".into(), "c1".into()),
                ("p2".into(), "c1".into()),
                ("p2".into(), "c2".into()),
            ]
        );
        let live_links = conn
            .prepare(
                "SELECT project_id,character_card_id FROM project_character_cards
                 ORDER BY project_id,character_card_id",
            )
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<Result<Vec<(String, String)>, _>>()
            .unwrap();
        assert_eq!(live_links, legacy_links);
        assert_eq!(
            conn.query_row(
                "SELECT project_id FROM character_cards WHERE id='c1'",
                [],
                |r| { r.get::<_, String>(0) }
            )
            .unwrap(),
            "p1"
        );
        assert_eq!(
            conn.query_row("SELECT COUNT(*) FROM card_dependents", [], |r| {
                r.get::<_, i32>(0)
            })
            .unwrap(),
            2
        );

        let mut fk_stmt = conn
            .prepare("PRAGMA foreign_key_list(\"project_character_cards\")")
            .unwrap();
        let fks = fk_stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                ))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(
            fks,
            vec![
                (
                    "character_cards".into(),
                    "character_card_id".into(),
                    "id".into(),
                    "NO ACTION".into(),
                    "CASCADE".into()
                ),
                (
                    "projects".into(),
                    "project_id".into(),
                    "id".into(),
                    "NO ACTION".into(),
                    "CASCADE".into()
                ),
            ]
        );
        assert_eq!(
            conn.query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| {
                r.get::<_, i32>(0)
            })
            .unwrap(),
            0
        );
        assert_eq!(
            conn.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))
                .unwrap(),
            "ok"
        );

        conn.execute("DELETE FROM projects WHERE id='p2'", [])
            .unwrap();
        assert_eq!(
            conn.query_row(
                "SELECT COUNT(*) FROM project_character_cards WHERE project_id='p2'",
                [],
                |r| { r.get::<_, i32>(0) }
            )
            .unwrap(),
            0
        );
        assert_eq!(
            conn.query_row(
                "SELECT COUNT(*) FROM character_cards WHERE id='c1'",
                [],
                |r| { r.get::<_, i32>(0) }
            )
            .unwrap(),
            1
        );
        assert_eq!(
            conn.query_row(
                "SELECT COUNT(*) FROM character_cards WHERE id='c2'",
                [],
                |r| { r.get::<_, i32>(0) }
            )
            .unwrap(),
            0
        );
        assert_eq!(
            conn.query_row(
                "SELECT COUNT(*) FROM card_dependents WHERE id='d2'",
                [],
                |r| { r.get::<_, i32>(0) }
            )
            .unwrap(),
            1
        );
        conn.execute("DELETE FROM character_cards WHERE id='c1'", [])
            .unwrap();
        assert_eq!(
            conn.query_row(
                "SELECT COUNT(*) FROM project_character_cards WHERE character_card_id='c1'",
                [],
                |r| { r.get::<_, i32>(0) }
            )
            .unwrap(),
            0
        );
        drop(fk_stmt);
        drop(conn);
        drop(db);

        let snapshot = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|candidate| {
                candidate
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("divergent-v5.db.bak-v5-")
            })
            .expect("startup must leave a v5 snapshot");
        let original = Connection::open(snapshot).unwrap();
        assert_eq!(get_version(&original).unwrap(), 5);
        assert!(original
            .query_row(
                "SELECT sql FROM sqlite_master WHERE name='character_cards'",
                [],
                |r| { r.get::<_, String>(0) }
            )
            .unwrap()
            .contains("group_id"));
        assert_eq!(
            original
                .query_row("SELECT COUNT(*) FROM character_card_groups", [], |r| {
                    r.get::<_, i32>(0)
                })
                .unwrap(),
            1
        );
        assert_eq!(
            original
                .query_row(
                    "SELECT id || ':' || name || ':' || description FROM character_card_groups WHERE id='g1'",
                    [],
                    |r| r.get::<_, String>(0),
                )
                .unwrap(),
            "g1:Heroes:retained"
        );
        assert_eq!(
            original
                .query_row("SELECT COUNT(*) FROM character_cards", [], |r| r
                    .get::<_, i32>(0))
                .unwrap(),
            2
        );
        let original_cards = original
            .prepare(
                "SELECT id,group_id,name,voice_profile,vocabulary_notes,example_segment_ids,created_at,updated_at
                 FROM character_cards ORDER BY id",
            )
            .unwrap()
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, String>(7)?,
                ))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(original_cards, legacy_cards);
        assert_eq!(
            original
                .query_row("SELECT COUNT(*) FROM project_character_cards", [], |r| {
                    r.get::<_, i32>(0)
                })
                .unwrap(),
            3
        );
        let original_links = original
            .prepare(
                "SELECT project_id,character_card_id FROM project_character_cards
                 ORDER BY project_id,character_card_id",
            )
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<Result<Vec<(String, String)>, _>>()
            .unwrap();
        assert_eq!(original_links, legacy_links);
        assert_eq!(
            original
                .query_row("SELECT body FROM card_dependents WHERE id='d2'", [], |r| {
                    r.get::<_, String>(0)
                })
                .unwrap(),
            "keep c2"
        );
        drop(original);

        let snapshots_before_reopen = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("divergent-v5.db.bak-v5-")
            })
            .count();
        let db2 = Database::new(path).unwrap();
        let check = db2.get().unwrap();
        assert_eq!(
            check
                .query_row("SELECT COUNT(*) FROM project_character_cards", [], |r| {
                    r.get::<_, i32>(0)
                })
                .unwrap(),
            0
        );
        drop(check);
        drop(db2);
        let snapshots_after_reopen = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("divergent-v5.db.bak-v5-")
            })
            .count();
        assert_eq!(snapshots_after_reopen, snapshots_before_reopen);
    }

    #[test]
    fn current_layout_v5_normalization_failure_rolls_back_every_mutation() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("atomic-current-v5.db");
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA foreign_keys=ON;
             CREATE TABLE schema_version(version INTEGER PRIMARY KEY);
             INSERT INTO schema_version VALUES (5);
             CREATE TABLE clients(id TEXT PRIMARY KEY, name TEXT NOT NULL);
             CREATE TABLE projects(
                 id TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 source_lang TEXT NOT NULL,
                 target_lang TEXT NOT NULL,
                 created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
                 modified_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
                 path TEXT NOT NULL,
                 settings TEXT NOT NULL,
                 stats TEXT NOT NULL DEFAULT '{}',
                 client_id TEXT,
                 FOREIGN KEY(client_id) REFERENCES clients(id) ON DELETE SET NULL
             );
             INSERT INTO projects(id,name,source_lang,target_lang,path,settings,stats) VALUES ('p','P','en','ja','/p','{}','{}');
             CREATE TABLE character_cards(
                 id TEXT PRIMARY KEY,
                 project_id TEXT NOT NULL,
                 name TEXT NOT NULL,
                 data TEXT NOT NULL,
                 avatar_path TEXT,
                 revision INTEGER NOT NULL DEFAULT 1,
                 created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
                 modified_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
                 FOREIGN KEY(project_id) REFERENCES projects(id) ON DELETE CASCADE
             );
             INSERT INTO character_cards(id,project_id,name,data) VALUES ('c','p','Hero','before');
             CREATE TABLE project_character_cards_legacy(
                 project_id TEXT NOT NULL,
                 character_card_id TEXT NOT NULL,
                 PRIMARY KEY(project_id,character_card_id),
                 FOREIGN KEY(project_id) REFERENCES projects(id) ON DELETE CASCADE,
                 FOREIGN KEY(character_card_id) REFERENCES character_cards(id) ON DELETE CASCADE
             );
             INSERT INTO project_character_cards_legacy VALUES ('p','c');",
        )
        .unwrap();
        // Fires on whatever version normalization writes, so this keeps
        // testing the rollback rather than silently passing after a bump.
        let normalized_to = *LEGACY_CARD_LINEAGE_VERSIONS.end();
        raw.execute_batch(&format!(
            "CREATE TRIGGER fail_normalization BEFORE INSERT ON schema_version
               WHEN NEW.version = {normalized_to}
               BEGIN SELECT RAISE(ABORT, 'forced normalization failure'); END;
             PRAGMA wal_checkpoint(TRUNCATE);"
        ))
        .unwrap();
        drop(raw);
        let before_bytes = fs::read(&path).unwrap();

        let error = match Database::new(path.clone()) {
            Ok(_) => panic!("normalization failure fixture unexpectedly opened"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("forced normalization failure"));
        let after_bytes = fs::read(&path).unwrap();
        assert_eq!(after_bytes, before_bytes);

        let unchanged = Connection::open(&path).unwrap();
        let versions = unchanged
            .prepare("SELECT version FROM schema_version ORDER BY version")
            .unwrap()
            .query_map([], |r| r.get::<_, i32>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(versions, vec![5]);
        assert!(!table_exists(&unchanged, "project_character_cards").unwrap());
        assert!(table_exists(&unchanged, "project_character_cards_legacy").unwrap());
        assert_eq!(
            unchanged
                .query_row("SELECT data FROM character_cards WHERE id='c'", [], |r| {
                    r.get::<_, String>(0)
                })
                .unwrap(),
            "before"
        );
        assert_eq!(
            unchanged
                .query_row(
                    "SELECT COUNT(*) FROM project_character_cards_legacy",
                    [],
                    |r| { r.get::<_, i32>(0) }
                )
                .unwrap(),
            1
        );
        drop(unchanged);

        let snapshot = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|candidate| {
                candidate
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("atomic-current-v5.db.bak-v5-")
            })
            .expect("failed startup must still have a pre-mutation snapshot");
        let original = Connection::open(snapshot).unwrap();
        assert_eq!(get_version(&original).unwrap(), 5);
        assert_eq!(
            original
                .query_row("SELECT data FROM character_cards WHERE id='c'", [], |r| {
                    r.get::<_, String>(0)
                })
                .unwrap(),
            "before"
        );
    }

    #[test]
    fn v5_admission_rejects_hidden_generated_card_columns_without_mutation() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("hidden-card-v5.db");
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch(
            "PRAGMA foreign_keys=ON;
             CREATE TABLE schema_version(version INTEGER PRIMARY KEY);
             INSERT INTO schema_version VALUES (5);
             CREATE TABLE projects(
                 id TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 source_lang TEXT NOT NULL,
                 target_lang TEXT NOT NULL,
                 created_at TEXT NOT NULL,
                 modified_at TEXT NOT NULL,
                 path TEXT NOT NULL,
                 settings TEXT NOT NULL,
                 stats TEXT NOT NULL DEFAULT '{}',
                 client_id TEXT
             );
             INSERT INTO projects VALUES ('p','Project','en','ja','2020','2021','/p','{}','{}',NULL);
             CREATE TABLE character_cards(
                 id TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 voice_profile TEXT NOT NULL,
                 created_at TEXT NOT NULL,
                 updated_at TEXT NOT NULL,
                 generated_marker TEXT GENERATED ALWAYS AS (name) STORED
             );
             INSERT INTO character_cards(id,name,voice_profile,created_at,updated_at) VALUES ('c','Hero','calm','2020','2021');
             CREATE TABLE project_character_cards(
                 project_id TEXT NOT NULL,
                 character_card_id TEXT NOT NULL,
                 PRIMARY KEY(project_id,character_card_id),
                 FOREIGN KEY(project_id) REFERENCES projects(id) ON DELETE CASCADE,
                 FOREIGN KEY(character_card_id) REFERENCES character_cards(id) ON DELETE CASCADE
             );
             INSERT INTO project_character_cards VALUES ('p','c');",
        )
        .unwrap();
        drop(raw);
        let error = match Database::new(path.clone()) {
            Ok(_) => panic!("generated legacy card column was admitted"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("lineage"));
        let unchanged = Connection::open(path).unwrap();
        assert_eq!(get_version(&unchanged).unwrap(), 5);
        assert_eq!(
            unchanged
                .query_row(
                    "SELECT generated_marker FROM character_cards WHERE id='c'",
                    [],
                    |r| { r.get::<_, String>(0) }
                )
                .unwrap(),
            "Hero"
        );
        assert!(!table_exists(&unchanged, "character_cards_legacy").unwrap());
    }

    #[test]
    fn v5_admission_rejects_wrong_defaults_and_foreign_key_actions_without_mutation() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("wrong-default-v5.db");
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch(
            "PRAGMA foreign_keys=ON;
             CREATE TABLE schema_version(version INTEGER PRIMARY KEY);
             INSERT INTO schema_version VALUES (5);
             CREATE TABLE projects(
                 id TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 source_lang TEXT NOT NULL,
                 target_lang TEXT NOT NULL,
                 created_at TEXT NOT NULL,
                 modified_at TEXT NOT NULL,
                 path TEXT NOT NULL,
                 settings TEXT NOT NULL,
                 stats TEXT NOT NULL DEFAULT '{}',
                 client_id TEXT
             );
             INSERT INTO projects VALUES ('p','Project','en','ja','2020','2021','/p','{}','{}',NULL);
             CREATE TABLE character_cards(
                 id TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 voice_profile TEXT NOT NULL,
                 created_at TEXT NOT NULL DEFAULT 'wrong',
                 updated_at TEXT NOT NULL
             );
             INSERT INTO character_cards(id,name,voice_profile,created_at,updated_at) VALUES ('c','Hero','calm','2020','2021');
             CREATE TABLE project_character_cards(
                 project_id TEXT NOT NULL,
                 character_card_id TEXT NOT NULL,
                 PRIMARY KEY(project_id,character_card_id),
                 FOREIGN KEY(project_id) REFERENCES projects(id) ON DELETE CASCADE,
                 FOREIGN KEY(character_card_id) REFERENCES character_cards(id) ON DELETE SET NULL
             );
             INSERT INTO project_character_cards VALUES ('p','c');",
        )
        .unwrap();
        drop(raw);
        let error = match Database::new(path.clone()) {
            Ok(_) => panic!("wrong legacy default/FK action was admitted"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("lineage"));
        let unchanged = Connection::open(path).unwrap();
        assert_eq!(get_version(&unchanged).unwrap(), 5);
        assert!(!table_exists(&unchanged, "character_cards_legacy").unwrap());
        assert!(unchanged
            .query_row(
                "SELECT sql FROM sqlite_master WHERE name='project_character_cards'",
                [],
                |r| { r.get::<_, String>(0) }
            )
            .unwrap()
            .contains("SET NULL"));
    }

    #[test]
    fn v5_admission_rejects_wrong_current_card_foreign_key_without_mutation() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("wrong-card-fk-v5.db");
        let raw = Connection::open(&path).unwrap();
        raw.execute_batch(
            "PRAGMA foreign_keys=ON;
             CREATE TABLE schema_version(version INTEGER PRIMARY KEY);
             INSERT INTO schema_version VALUES (5);
             CREATE TABLE clients(id TEXT PRIMARY KEY, name TEXT NOT NULL);
             CREATE TABLE projects(
                 id TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 source_lang TEXT NOT NULL,
                 target_lang TEXT NOT NULL,
                 created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
                 modified_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
                 path TEXT NOT NULL,
                 settings TEXT NOT NULL,
                 stats TEXT NOT NULL DEFAULT '{}',
                 client_id TEXT,
                 FOREIGN KEY(client_id) REFERENCES clients(id) ON DELETE SET NULL
             );
             INSERT INTO projects(id,name,source_lang,target_lang,path,settings,stats) VALUES ('p','Project','en','ja','/p','{}','{}');
             CREATE TABLE other_projects(id TEXT PRIMARY KEY);
             CREATE TABLE character_cards(
                 id TEXT PRIMARY KEY,
                 project_id TEXT NOT NULL,
                 name TEXT NOT NULL,
                 data TEXT NOT NULL,
                 avatar_path TEXT,
                 revision INTEGER NOT NULL DEFAULT 1,
                 created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
                 modified_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
                 FOREIGN KEY(project_id) REFERENCES other_projects(id) ON DELETE CASCADE
             );
             INSERT INTO other_projects VALUES ('p');
             INSERT INTO character_cards(id,project_id,name,data) VALUES ('c','p','Hero','before');
             CREATE TABLE project_character_cards(
                 project_id TEXT NOT NULL,
                 character_card_id TEXT NOT NULL,
                 PRIMARY KEY(project_id,character_card_id),
                 FOREIGN KEY(project_id) REFERENCES projects(id) ON DELETE CASCADE,
                 FOREIGN KEY(character_card_id) REFERENCES character_cards(id) ON DELETE CASCADE
             );
             INSERT INTO project_character_cards VALUES ('p','c');",
        )
        .unwrap();
        drop(raw);
        let error = match Database::new(path.clone()) {
            Ok(_) => panic!("wrong current card FK was admitted"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("lineage"));
        let unchanged = Connection::open(path).unwrap();
        assert_eq!(get_version(&unchanged).unwrap(), 5);
        assert_eq!(
            unchanged
                .query_row("SELECT data FROM character_cards WHERE id='c'", [], |r| {
                    r.get::<_, String>(0)
                })
                .unwrap(),
            "before"
        );
        assert!(!table_exists(&unchanged, "character_cards_legacy").unwrap());
    }

    fn create_current_v5_default_fixture(
        path: &std::path::Path,
        created_at_default: &str,
        stats_default: &str,
    ) {
        let raw = Connection::open(path).unwrap();
        let sql = format!(
            "PRAGMA foreign_keys=ON;
             CREATE TABLE schema_version(version INTEGER PRIMARY KEY);
             INSERT INTO schema_version VALUES (5);
             CREATE TABLE clients(id TEXT PRIMARY KEY, name TEXT NOT NULL);
             CREATE TABLE projects(
                 id TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 source_lang TEXT NOT NULL,
                 target_lang TEXT NOT NULL,
                 created_at TEXT NOT NULL DEFAULT {created_at_default},
                 modified_at TEXT NOT NULL DEFAULT {created_at_default},
                 path TEXT NOT NULL,
                 settings TEXT NOT NULL,
                 stats TEXT NOT NULL DEFAULT {stats_default},
                 client_id TEXT,
                 FOREIGN KEY(client_id) REFERENCES clients(id) ON DELETE SET NULL
             );
             INSERT INTO projects(id,name,source_lang,target_lang,created_at,modified_at,path,settings,stats)
                 VALUES ('p','Project','en','ja','2020','2021','/p','{{}}',{stats_default});
             CREATE TABLE character_cards(
                 id TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 voice_profile TEXT NOT NULL,
                 created_at TEXT NOT NULL,
                 updated_at TEXT NOT NULL
             );
             INSERT INTO character_cards VALUES ('c','Hero','calm','2020','2021');
             CREATE TABLE project_character_cards(
                 project_id TEXT NOT NULL,
                 character_card_id TEXT NOT NULL,
                 PRIMARY KEY(project_id,character_card_id),
                 FOREIGN KEY(project_id) REFERENCES projects(id) ON DELETE CASCADE,
                 FOREIGN KEY(character_card_id) REFERENCES character_cards(id) ON DELETE CASCADE
             );
             INSERT INTO project_character_cards VALUES ('p','c');"
        );
        raw.execute_batch(&sql).unwrap();
    }

    #[test]
    fn schema_token_normalization_preserves_quoted_content_and_ignores_comments() {
        assert_eq!(
            normalize_schema_token(
                " STRFTIME(/* ignored */ '%Y-%m-%dT%H:%M:%SZ', 'NOW' ) -- trailing comment"
            ),
            "strftime('%Y-%m-%dT%H:%M:%SZ','NOW')"
        );
        assert_eq!(normalize_schema_token("[A b] /* ignored */"), "[A b]");
        assert_eq!(normalize_schema_token("'A ''b'' c'"), "'A ''b'' c'");
        assert_eq!(normalize_schema_token("`A b``c`"), "`A b``c`");
        assert_eq!(normalize_schema_token("\"A b\"\"c\""), "\"A b\"\"c\"");
        assert_ne!(
            normalize_schema_token("'{ }'"),
            normalize_schema_token("'{}'")
        );
    }

    #[test]
    fn v5_admission_rejects_case_sensitive_strftime_default_without_mutation() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("case-sensitive-strftime-v5.db");
        create_current_v5_default_fixture(&path, "(strftime('%y-%m-%dT%H:%M:%SZ','now'))", "'{}'");

        let error = match Database::new(path.clone()) {
            Ok(_) => panic!("case-sensitive strftime default was admitted"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("lineage"));
        let unchanged = Connection::open(path).unwrap();
        assert_eq!(get_version(&unchanged).unwrap(), 5);
        assert!(unchanged
            .query_row(
                "SELECT sql FROM sqlite_master WHERE name='projects'",
                [],
                |r| { r.get::<_, String>(0) }
            )
            .unwrap()
            .contains("%y-%m-%dT%H:%M:%SZ"));
        assert!(!table_exists(&unchanged, "character_cards_legacy").unwrap());
    }

    #[test]
    fn v5_admission_rejects_whitespace_bearing_json_default_without_mutation() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("whitespace-json-v5.db");
        create_current_v5_default_fixture(&path, "(strftime('%Y-%m-%dT%H:%M:%SZ','now'))", "'{ }'");

        let error = match Database::new(path.clone()) {
            Ok(_) => panic!("whitespace-bearing JSON default was admitted"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("lineage"));
        let unchanged = Connection::open(path).unwrap();
        assert_eq!(get_version(&unchanged).unwrap(), 5);
        assert!(unchanged
            .query_row(
                "SELECT sql FROM sqlite_master WHERE name='projects'",
                [],
                |r| { r.get::<_, String>(0) }
            )
            .unwrap()
            .contains("DEFAULT '{ }'"));
        assert!(!table_exists(&unchanged, "character_cards_legacy").unwrap());
    }

    // ====================================================================
    // L04-06 item 1: adopting `settings.tm_ids` into `project_tm_links`
    // ====================================================================

    /// A project as it exists in the wild before this slice: memories named
    /// only in the settings blob, no link rows at all.
    fn seed_unadopted_project(conn: &Connection, tm_ids: &[Uuid]) -> Uuid {
        let project = Uuid::new_v4();
        for tm in tm_ids {
            conn.execute(
                "INSERT INTO translation_memories (id, name, tm_type, source_lang, target_lang)
                 VALUES (?1, ?2, 'project', 'ja-JP', 'en-US')",
                rusqlite::params![tm.to_string(), format!("TM {tm}")],
            )
            .unwrap();
        }
        let settings = serde_json::json!({
            "tm_ids": tm_ids.iter().map(|id| id.to_string()).collect::<Vec<_>>(),
            "glossary_ids": [],
        })
        .to_string();
        conn.execute(
            "INSERT INTO projects (id, name, source_lang, target_lang, path, settings, stats,
                                   created_at, modified_at)
             VALUES (?1, 'Legacy', 'ja-JP', 'en-US', '.', ?2, '{}',
                     '1970-01-01T00:00:00Z', '1970-01-01T00:00:00Z')",
            rusqlite::params![project.to_string(), settings],
        )
        .unwrap();
        project
    }

    fn link_rows(conn: &Connection, project: &Uuid) -> Vec<(String, i64, i64)> {
        let mut stmt = conn
            .prepare(
                "SELECT tm_id, priority, read_only FROM project_tm_links
                 WHERE project_id = ? ORDER BY priority, tm_id",
            )
            .unwrap();
        stmt.query_map([project.to_string()], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
    }

    #[test]
    fn adoption_writes_settings_tm_ids_as_links_in_array_order() {
        let db = Database::in_memory().unwrap();
        let mut conn = db.get().unwrap();
        let first = Uuid::new_v4();
        let second = Uuid::new_v4();
        let project = seed_unadopted_project(&conn, &[first, second]);

        assert!(link_rows(&conn, &project).is_empty(), "before");
        assert!(requires_tm_link_adoption(&conn).unwrap());

        migrate(&mut conn).unwrap();

        assert_eq!(
            link_rows(&conn, &project),
            vec![(first.to_string(), 0, 0), (second.to_string(), 1, 0)],
            "after"
        );
    }

    #[test]
    fn adoption_runs_once_and_a_second_open_changes_nothing() {
        let db = Database::in_memory().unwrap();
        let mut conn = db.get().unwrap();
        let tm = Uuid::new_v4();
        let project = seed_unadopted_project(&conn, &[tm]);

        migrate(&mut conn).unwrap();
        let after_first = link_rows(&conn, &project);
        assert!(!requires_tm_link_adoption(&conn).unwrap());

        // A translator then unlinks it deliberately and clears the mirror.
        assert_eq!(adopt_settings_tm_links(&conn).unwrap(), 0);
        assert_eq!(link_rows(&conn, &project), after_first);

        migrate(&mut conn).unwrap();
        assert_eq!(link_rows(&conn, &project), after_first);
    }

    /// The one rule that protects a deliberate unlink: a project that already
    /// has links is left exactly as it is, even when its settings blob names
    /// a memory the links do not.
    #[test]
    fn adoption_does_not_disturb_a_project_that_already_has_links() {
        let db = Database::in_memory().unwrap();
        let conn = db.get().unwrap();
        let kept = Uuid::new_v4();
        let dropped = Uuid::new_v4();
        let project = seed_unadopted_project(&conn, &[kept, dropped]);
        conn.execute(
            "INSERT INTO project_tm_links (project_id, tm_id, priority, read_only)
             VALUES (?1, ?2, 4, 1)",
            rusqlite::params![project.to_string(), kept.to_string()],
        )
        .unwrap();

        assert!(!requires_tm_link_adoption(&conn).unwrap());
        assert_eq!(adopt_settings_tm_links(&conn).unwrap(), 0);
        assert_eq!(
            link_rows(&conn, &project),
            vec![(kept.to_string(), 4, 1)],
            "the read-only flag and the deliberate omission both survive"
        );
    }

    #[test]
    fn adoption_skips_a_memory_the_database_does_not_have() {
        let db = Database::in_memory().unwrap();
        let conn = db.get().unwrap();
        let real = Uuid::new_v4();
        let project = seed_unadopted_project(&conn, &[real]);
        let ghost = Uuid::new_v4();
        conn.execute(
            "UPDATE projects SET settings = ?2 WHERE id = ?1",
            rusqlite::params![
                project.to_string(),
                serde_json::json!({ "tm_ids": [ghost.to_string(), real.to_string()] }).to_string()
            ],
        )
        .unwrap();

        assert_eq!(adopt_settings_tm_links(&conn).unwrap(), 1);
        assert_eq!(link_rows(&conn, &project), vec![(real.to_string(), 0, 0)]);
    }

    #[test]
    fn adoption_ignores_a_project_with_no_memories_and_unreadable_settings() {
        let db = Database::in_memory().unwrap();
        let conn = db.get().unwrap();
        let empty = seed_unadopted_project(&conn, &[]);
        let broken = seed_unadopted_project(&conn, &[]);
        conn.execute(
            "UPDATE projects SET settings = 'not json' WHERE id = ?1",
            [broken.to_string()],
        )
        .unwrap();

        assert_eq!(adopt_settings_tm_links(&conn).unwrap(), 0);
        assert!(link_rows(&conn, &empty).is_empty());
        assert!(link_rows(&conn, &broken).is_empty());
    }

    // ====================================================================
    // L05-04 item 1: adopting `settings.glossary_ids` into
    // `project_glossary_links`
    // ====================================================================

    /// A project as it exists in the wild before L05-04: glossaries named only
    /// in the settings blob, no link rows at all.
    fn seed_unadopted_glossary_project(conn: &Connection, glossary_ids: &[Uuid]) -> Uuid {
        let project = Uuid::new_v4();
        for glossary in glossary_ids {
            conn.execute(
                "INSERT INTO glossaries (id, name, source_lang, target_lang)
                 VALUES (?1, ?2, 'ja-JP', 'en-US')",
                rusqlite::params![glossary.to_string(), format!("Glossary {glossary}")],
            )
            .unwrap();
        }
        let settings = serde_json::json!({
            "tm_ids": [],
            "glossary_ids": glossary_ids.iter().map(|id| id.to_string()).collect::<Vec<_>>(),
        })
        .to_string();
        conn.execute(
            "INSERT INTO projects (id, name, source_lang, target_lang, path, settings, stats,
                                   created_at, modified_at)
             VALUES (?1, 'Legacy', 'ja-JP', 'en-US', '.', ?2, '{}',
                     '1970-01-01T00:00:00Z', '1970-01-01T00:00:00Z')",
            rusqlite::params![project.to_string(), settings],
        )
        .unwrap();
        project
    }

    fn glossary_link_rows(conn: &Connection, project: &Uuid) -> Vec<(String, i64)> {
        let mut stmt = conn
            .prepare(
                "SELECT glossary_id, priority FROM project_glossary_links
                 WHERE project_id = ? ORDER BY priority, glossary_id",
            )
            .unwrap();
        stmt.query_map([project.to_string()], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    }

    #[test]
    fn glossary_adoption_writes_settings_glossary_ids_as_links_in_array_order() {
        let db = Database::in_memory().unwrap();
        let mut conn = db.get().unwrap();
        let first = Uuid::new_v4();
        let second = Uuid::new_v4();
        let project = seed_unadopted_glossary_project(&conn, &[first, second]);

        assert!(glossary_link_rows(&conn, &project).is_empty(), "before");
        assert!(requires_glossary_link_adoption(&conn).unwrap());

        migrate(&mut conn).unwrap();

        assert_eq!(
            glossary_link_rows(&conn, &project),
            vec![(first.to_string(), 0), (second.to_string(), 1)],
            "after"
        );
    }

    #[test]
    fn glossary_adoption_runs_once_and_a_second_open_changes_nothing() {
        let db = Database::in_memory().unwrap();
        let mut conn = db.get().unwrap();
        let glossary = Uuid::new_v4();
        let project = seed_unadopted_glossary_project(&conn, &[glossary]);

        migrate(&mut conn).unwrap();
        let after_first = glossary_link_rows(&conn, &project);
        assert!(!requires_glossary_link_adoption(&conn).unwrap());

        assert_eq!(adopt_settings_glossary_links(&conn).unwrap(), 0);
        assert_eq!(glossary_link_rows(&conn, &project), after_first);

        migrate(&mut conn).unwrap();
        assert_eq!(glossary_link_rows(&conn, &project), after_first);
    }

    /// The one rule that protects a deliberate unlink: a project that already
    /// has links is left exactly as it is, even when its settings blob names a
    /// glossary the links do not.
    #[test]
    fn glossary_adoption_does_not_disturb_a_project_that_already_has_links() {
        let db = Database::in_memory().unwrap();
        let conn = db.get().unwrap();
        let kept = Uuid::new_v4();
        let dropped = Uuid::new_v4();
        let project = seed_unadopted_glossary_project(&conn, &[kept, dropped]);
        conn.execute(
            "INSERT INTO project_glossary_links (project_id, glossary_id, priority)
             VALUES (?1, ?2, 4)",
            rusqlite::params![project.to_string(), kept.to_string()],
        )
        .unwrap();

        assert!(!requires_glossary_link_adoption(&conn).unwrap());
        assert_eq!(adopt_settings_glossary_links(&conn).unwrap(), 0);
        assert_eq!(
            glossary_link_rows(&conn, &project),
            vec![(kept.to_string(), 4)],
            "the priority and the deliberate omission both survive"
        );
    }

    #[test]
    fn glossary_adoption_skips_a_glossary_the_database_does_not_have() {
        let db = Database::in_memory().unwrap();
        let conn = db.get().unwrap();
        let real = Uuid::new_v4();
        let project = seed_unadopted_glossary_project(&conn, &[real]);
        let ghost = Uuid::new_v4();
        conn.execute(
            "UPDATE projects SET settings = ?2 WHERE id = ?1",
            rusqlite::params![
                project.to_string(),
                serde_json::json!({ "glossary_ids": [ghost.to_string(), real.to_string()] })
                    .to_string()
            ],
        )
        .unwrap();

        assert_eq!(adopt_settings_glossary_links(&conn).unwrap(), 1);
        assert_eq!(
            glossary_link_rows(&conn, &project),
            vec![(real.to_string(), 0)]
        );
    }

    #[test]
    fn glossary_adoption_ignores_a_project_with_no_glossaries_and_unreadable_settings() {
        let db = Database::in_memory().unwrap();
        let conn = db.get().unwrap();
        let empty = seed_unadopted_glossary_project(&conn, &[]);
        let broken = seed_unadopted_glossary_project(&conn, &[]);
        conn.execute(
            "UPDATE projects SET settings = 'not json' WHERE id = ?1",
            [broken.to_string()],
        )
        .unwrap();

        assert_eq!(adopt_settings_glossary_links(&conn).unwrap(), 0);
        assert!(glossary_link_rows(&conn, &empty).is_empty());
        assert!(glossary_link_rows(&conn, &broken).is_empty());
    }

    /// A duplicated id in the mirror is adopted once, at its first position.
    #[test]
    fn glossary_adoption_deduplicates_the_settings_array() {
        let db = Database::in_memory().unwrap();
        let conn = db.get().unwrap();
        let glossary = Uuid::new_v4();
        let project = seed_unadopted_glossary_project(&conn, &[glossary]);
        conn.execute(
            "UPDATE projects SET settings = ?2 WHERE id = ?1",
            rusqlite::params![
                project.to_string(),
                serde_json::json!({
                    "glossary_ids": [glossary.to_string(), glossary.to_string()]
                })
                .to_string()
            ],
        )
        .unwrap();

        assert_eq!(adopt_settings_glossary_links(&conn).unwrap(), 1);
        assert_eq!(
            glossary_link_rows(&conn, &project),
            vec![(glossary.to_string(), 0)]
        );
    }
}
