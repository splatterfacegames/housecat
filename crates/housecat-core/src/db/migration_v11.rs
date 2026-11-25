//! Schema 11's one-shot data step: a card becomes the sheet of a narrative
//! character's phase, speaker links become aliases, and a translation
//! memory may be a client TM.
//!
//! This file and the old-archive reader (`db/legacy_archive.rs`) are the
//! only code that may name the schema-10 speaker-link table; a source scan
//! (`tests::nothing_else_names_the_retired_speaker_link_table`) fails the
//! build's tests if anything else does.
//!
//! **One-way.** A schema-11 database cannot be opened by an older build
//! (it refuses a newer version). The way back is the copy taken before the
//! step changes anything, `<db>.pre-v11`.

use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use super::{add_declared_column, column_exists, declared_sql, schema_object_exists, table_exists, MigrationError, MigrationResult};
use crate::db::card_sheet::{
    self, insert_planned_alias_on, insert_sheet_rows_on, plan_link_aliases, sheet_for_card, CardSheet, LegacySpeakerLink,
    LinkOutcome, PlannedAlias, SheetCard, SkippedLink,
};

/// The schema-10 table that mapped a speaker tag straight to a card.
pub(crate) const LEGACY_SPEAKER_LINK_TABLE: &str = "speaker_card_links";

/// The version this step brings a database to.
pub const V11: i32 = 11;

/// What the v11 step did. Stored in `schema_migration_reports` (as JSON and
/// as text) and, for a file-backed database that was upgraded, written
/// beside it as `<db>.v11-report.txt`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct V11Report {
    /// The schema the database was at before the step (0: a new database).
    pub from_version: i32,
    pub created_at: String,
    /// Every card that had no character, with the character and phase made
    /// for it (keyed from the card's id).
    pub sheets: Vec<CardSheet>,
    /// Every speaker link that became a project-scoped alias.
    pub aliases: Vec<PlannedAlias>,
    /// Every speaker link that did not: already resolved, a conflict, a
    /// dangling card or a blank tag.
    pub skipped_links: Vec<SkippedLink>,
    /// Whether the speaker-link table was there to drop.
    pub link_table_dropped: bool,
    /// Whether `translation_memories` was rebuilt to accept `client`.
    pub tm_table_rebuilt: bool,
    /// Rows `translation_memories` held, before and after (equal).
    pub tm_rows: i64,
}

impl V11Report {
    /// Links that were not converted because their tag already resolves to
    /// another character.
    pub fn conflicts(&self) -> impl Iterator<Item = &SkippedLink> {
        self.skipped_links.iter().filter(|s| matches!(s.outcome, LinkOutcome::Conflict { .. }))
    }

    /// Whether the step created or changed anything.
    pub fn changed_anything(&self) -> bool {
        !self.sheets.is_empty() || !self.aliases.is_empty() || self.link_table_dropped || self.tm_table_rebuilt
    }

    /// The report as a person reads it. `backup` names the `.pre-v11` copy
    /// when it is known.
    pub fn to_text(&self, backup: Option<&Path>) -> String {
        let mut out = String::new();
        out.push_str("HouseCat schema 11 migration report\n");
        out.push_str("===================================\n\n");
        if self.from_version == 0 {
            out.push_str(&format!("A new database was created at schema 11 on {}.\n", self.created_at));
        } else {
            out.push_str(&format!("Upgraded from schema {} to 11 on {}.\n", self.from_version, self.created_at));
        }
        out.push_str(
            "This step is one-way: a schema-11 database cannot be opened by an older build of HouseCat.\n",
        );
        match backup {
            Some(path) => out.push_str(&format!("The copy taken before the step changed anything: {}\n", path.display())),
            None => out.push_str(
                "The copy taken before the step changed anything sits beside the database, named after it with `.pre-v11` appended.\n",
            ),
        }
        out.push('\n');

        out.push_str(&format!("Character cards made the sheet of a new narrative character ({})\n", self.sheets.len()));
        out.push_str("  Each character and phase is keyed from the card's id; none was matched by name.\n");
        for sheet in &self.sheets {
            out.push_str(&format!(
                "  - card {} \"{}\" (project {}): character {} (key {}), phase {} (key {})\n",
                sheet.card_id, sheet.character_name, sheet.project_id, sheet.character_id, sheet.character_key, sheet.phase_id, sheet.phase_key
            ));
        }
        out.push('\n');

        out.push_str(&format!("Speaker links converted to project aliases ({})\n", self.aliases.len()));
        for alias in &self.aliases {
            out.push_str(&format!(
                "  - project {}: \"{}\" -> character {} (card {}), alias {}\n",
                alias.project_id, alias.alias, alias.character_id, alias.card_id, alias.id
            ));
        }
        out.push('\n');

        let section = |out: &mut String, title: &str, pick: &dyn Fn(&LinkOutcome) -> bool, describe: &dyn Fn(&SkippedLink) -> String| {
            let rows: Vec<&SkippedLink> = self.skipped_links.iter().filter(|s| pick(&s.outcome)).collect();
            out.push_str(&format!("{title} ({})\n", rows.len()));
            for row in rows {
                out.push_str(&format!("  - {}\n", describe(row)));
            }
            out.push('\n');
        };
        section(
            &mut out,
            "CONFLICTS: speaker links not converted, because the tag already resolves to another character",
            &|o| matches!(o, LinkOutcome::Conflict { .. }),
            &|s| {
                let other = match &s.outcome {
                    LinkOutcome::Conflict { resolves_to_character_id } => resolves_to_character_id.as_str(),
                    _ => "",
                };
                format!(
                    "project {}: \"{}\" was mapped to card {} (character {}), but already resolves to character {}; the existing alias was kept",
                    s.link.project_id,
                    s.link.speaker,
                    s.link.card_id,
                    s.card_character_id.as_deref().unwrap_or("?"),
                    other
                )
            },
        );
        section(
            &mut out,
            "Speaker links already resolved by an existing alias",
            &|o| matches!(o, LinkOutcome::AlreadyResolves),
            &|s| format!("project {}: \"{}\" -> card {}", s.link.project_id, s.link.speaker, s.link.card_id),
        );
        section(
            &mut out,
            "Speaker links dropped because their card no longer exists",
            &|o| matches!(o, LinkOutcome::CardMissing),
            &|s| format!("project {}: \"{}\" -> card {}", s.link.project_id, s.link.speaker, s.link.card_id),
        );
        section(
            &mut out,
            "Speaker links dropped because their tag is blank",
            &|o| matches!(o, LinkOutcome::BlankTag),
            &|s| format!("project {}: {:?} -> card {}", s.link.project_id, s.link.speaker, s.link.card_id),
        );

        out.push_str(&format!(
            "Speaker-link table: {}\n",
            if self.link_table_dropped { "dropped (speaker tags now resolve only through character aliases)" } else { "not present" }
        ));
        out.push_str(&format!(
            "Translation memories: {}\n",
            if self.tm_table_rebuilt {
                format!("rebuilt so a memory may be a client TM; {} rows kept", self.tm_rows)
            } else {
                "already accept client TMs".to_string()
            }
        ));
        out
    }
}

/// A stored report, as `schema_report` returns it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StoredReport {
    pub version: i32,
    pub from_version: i32,
    pub created_at: String,
    pub report: V11Report,
    pub text: String,
}

/// The v11 report this database holds, if the step has run on it.
pub fn stored_v11_report(conn: &Connection) -> MigrationResult<Option<StoredReport>> {
    if !table_exists(conn, "schema_migration_reports")? {
        return Ok(None);
    }
    let row: Option<(i32, i32, String, String, String)> = conn
        .query_row(
            "SELECT version, from_version, created_at, report_json, report_text FROM schema_migration_reports WHERE version = ?1",
            [V11],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
        )
        .optional()?;
    let Some((version, from_version, created_at, json, text)) = row else {
        return Ok(None);
    };
    let report: V11Report = serde_json::from_str(&json)
        .map_err(|e| MigrationError::MigrationFailed(V11, format!("stored v11 report is unreadable: {e}")))?;
    Ok(Some(StoredReport { version, from_version, created_at, report, text }))
}

/// `<db>.pre-v11`.
pub fn pre_v11_path(database_path: &Path) -> PathBuf {
    sibling(database_path, "pre-v11")
}

/// `<db>.v11-report.txt`.
pub fn v11_report_path(database_path: &Path) -> PathBuf {
    sibling(database_path, "v11-report.txt")
}

fn sibling(database_path: &Path, suffix: &str) -> PathBuf {
    let mut name = database_path.file_name().map(|n| n.to_os_string()).unwrap_or_else(|| "housecat.db".into());
    name.push(".");
    name.push(suffix);
    database_path.with_file_name(name)
}

/// Copy a file-backed database to `<db>.pre-v11` before the v11 step
/// changes anything. The first copy is kept: an existing `.pre-v11` is never
/// overwritten, and one whose bytes differ from this copy is reported on
/// stderr and left as it is. Returns the path of the copy that stands.
pub fn snapshot_pre_v11(source: &Connection, database_path: &Path) -> MigrationResult<PathBuf> {
    if database_path == Path::new(":memory:") {
        return Err(MigrationError::InMemoryBackup);
    }
    let target = pre_v11_path(database_path);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let partial = sibling(database_path, &format!("pre-v11.partial-{stamp}"));
    let result = (|| -> MigrationResult<()> {
        let mut dest = Connection::open(&partial).map_err(|e| MigrationError::Backup(std::io::Error::other(e)))?;
        let backup = rusqlite::backup::Backup::new(source, &mut dest).map_err(|e| MigrationError::Backup(std::io::Error::other(e)))?;
        backup
            .run_to_completion(100, std::time::Duration::from_millis(10), None)
            .map_err(|e| MigrationError::Backup(std::io::Error::other(e)))?;
        drop(backup);
        drop(dest);
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&partial)
            .and_then(|f| f.sync_all())
            .map_err(MigrationError::Backup)?;
        Ok(())
    })();
    if let Err(error) = result {
        let _ = std::fs::remove_file(&partial);
        return Err(error);
    }
    if target.exists() {
        let same = std::fs::read(&partial).ok() == std::fs::read(&target).ok();
        let _ = std::fs::remove_file(&partial);
        if !same {
            eprintln!(
                "Schema 11: {} already exists with different content; the first copy is kept and not overwritten",
                target.display()
            );
        }
        return Ok(target);
    }
    match crate::db::project_backup::no_replace_rename(&partial, &target) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            // Another opener won the race; theirs is the first copy.
            let _ = std::fs::remove_file(&partial);
        }
        Err(error) => {
            let _ = std::fs::remove_file(&partial);
            return Err(MigrationError::Backup(error));
        }
    }
    if let Some(parent) = target.parent() {
        let _ = crate::db::project_backup::sync_directory(parent);
    }
    eprintln!("Schema 11: copied the database to {} before upgrading it", target.display());
    Ok(target)
}

/// Write `<db>.v11-report.txt` from the stored report, when the step
/// upgraded an existing database and the file is not already there.
/// Returns the path when it was written.
pub fn write_v11_report_file(conn: &Connection, database_path: &Path) -> MigrationResult<Option<PathBuf>> {
    if database_path == Path::new(":memory:") {
        return Ok(None);
    }
    let Some(stored) = stored_v11_report(conn)? else {
        return Ok(None);
    };
    if stored.from_version == 0 {
        return Ok(None);
    }
    let path = v11_report_path(database_path);
    if path.exists() {
        return Ok(None);
    }
    let backup = pre_v11_path(database_path);
    let text = stored.report.to_text(backup.exists().then_some(backup.as_path()));
    std::fs::write(&path, text).map_err(MigrationError::Backup)?;
    Ok(Some(path))
}

// ============================================================================
// translation_memories: widen the tm_type CHECK to admit 'client'
// ============================================================================

/// Where the `tm_type IN (…)` list of a `CREATE TABLE` closes, and whether
/// it already admits `client`. `None` when the table has no such list (then
/// any value is accepted already).
fn tm_type_list_end(sql: &str) -> Option<(usize, bool)> {
    let lower = sql.to_ascii_lowercase();
    let mut from = 0;
    while let Some(found) = lower[from..].find("tm_type") {
        let after = from + found + "tm_type".len();
        from = after;
        let rest = &lower[after..];
        let trimmed = rest.trim_start();
        let Some(tail) = trimmed.strip_prefix("in") else { continue };
        if !tail.starts_with(|c: char| c.is_whitespace() || c == '(') {
            continue;
        }
        let tail = tail.trim_start();
        if !tail.starts_with('(') {
            continue;
        }
        let open = lower.len() - tail.len();
        let close = open + lower[open..].find(')')?;
        let list = &lower[open..close];
        if !list.contains("'master'") {
            continue;
        }
        return Some((close, list.contains("'client'")));
    }
    None
}

/// Read-only: does `translation_memories` exist with a `tm_type` CHECK that
/// refuses `client`? The caller turns foreign keys off before the step's
/// transaction when it does, because the rebuild drops the table.
pub fn tm_type_check_needs_widening(conn: &Connection) -> MigrationResult<bool> {
    let sql: Option<String> = conn
        .query_row("SELECT sql FROM sqlite_master WHERE type='table' AND name='translation_memories'", [], |r| r.get(0))
        .optional()?;
    Ok(sql.as_deref().and_then(tm_type_list_end).is_some_and(|(_, has_client)| !has_client))
}

/// Rebuild `translation_memories` with `'client'` added to its CHECK list:
/// the live definition is copied text for text (every column, default and
/// foreign key as it stands), every row is copied, and every index and
/// trigger on it is recreated from its own stored SQL. Requires foreign keys
/// to be off, or dropping the old table would cascade into its units.
fn widen_tm_type_check(conn: &Connection) -> MigrationResult<Option<i64>> {
    let sql: Option<String> = conn
        .query_row("SELECT sql FROM sqlite_master WHERE type='table' AND name='translation_memories'", [], |r| r.get(0))
        .optional()?;
    let Some(sql) = sql else { return Ok(None) };
    let Some((close, has_client)) = tm_type_list_end(&sql) else { return Ok(None) };
    if has_client {
        return Ok(None);
    }
    let foreign_keys: i64 = conn.query_row("PRAGMA foreign_keys", [], |r| r.get(0))?;
    if foreign_keys != 0 {
        return Err(MigrationError::MigrationFailed(
            V11,
            "translation_memories can only be rebuilt with foreign keys off; its units would cascade away".into(),
        ));
    }
    let widened = format!("{}, 'client'{}", &sql[..close], &sql[close..]);
    let lower = widened.to_ascii_lowercase();
    let name_at = lower
        .find("translation_memories")
        .ok_or_else(|| MigrationError::MigrationFailed(V11, "translation_memories definition does not name itself".into()))?;
    let rebuilt = format!(
        "{}translation_memories_v11_rebuild{}",
        &widened[..name_at],
        &widened[name_at + "translation_memories".len()..]
    );
    let dependents: Vec<String> = conn
        .prepare(
            "SELECT sql FROM sqlite_master
             WHERE tbl_name = 'translation_memories' AND type IN ('index', 'trigger') AND sql IS NOT NULL
             ORDER BY type, name",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let before: i64 = conn.query_row("SELECT COUNT(*) FROM translation_memories", [], |r| r.get(0))?;
    conn.execute_batch(&rebuilt)?;
    conn.execute_batch(
        "INSERT INTO translation_memories_v11_rebuild SELECT * FROM translation_memories;
         DROP TABLE translation_memories;
         ALTER TABLE translation_memories_v11_rebuild RENAME TO translation_memories;",
    )?;
    for statement in dependents {
        conn.execute_batch(&statement)?;
    }
    let after: i64 = conn.query_row("SELECT COUNT(*) FROM translation_memories", [], |r| r.get(0))?;
    if after != before {
        return Err(MigrationError::MigrationFailed(V11, format!("translation_memories kept {after} of {before} rows")));
    }
    Ok(Some(after))
}

/// Foreign-key violations the step could have caused, counted the same way
/// before and after so pre-existing damage in an old database is neither
/// blamed on the step nor hidden by it.
pub(super) fn fk_violations(conn: &Connection) -> MigrationResult<i64> {
    let mut total = 0;
    for table in [
        "translation_memories",
        "translation_units",
        "project_tm_links",
        "characters",
        "character_phases",
        "character_aliases",
        "project_characters",
        "character_cards",
    ] {
        if !table_exists(conn, table)? {
            continue;
        }
        let mut stmt = conn.prepare(&format!("PRAGMA foreign_key_check(\"{table}\")"))?;
        let mut rows = stmt.query([])?;
        while rows.next()?.is_some() {
            total += 1;
        }
    }
    Ok(total)
}

// ============================================================================
// The step
// ============================================================================

/// Migration 11. Runs inside the open's single transaction, after
/// convergence. Idempotent by construction (every card it touches gains a
/// character, the link table is dropped, the CHECK is widened), and the
/// version stamp keeps it from running twice anyway.
pub(super) fn install_v11(conn: &Connection, from_version: i32) -> MigrationResult<V11Report> {
    let mut report = V11Report {
        from_version,
        created_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        ..Default::default()
    };

    // The card columns and their indexes are declared in SCHEMA_SQL and
    // normally arrived through convergence; a direct call puts them back.
    for column in ["character_id", "phase_id"] {
        if !column_exists(conn, "character_cards", column)? {
            add_declared_column(conn, "character_cards", column)?;
        }
    }
    for index in ["idx_cards_character", "idx_cards_phase"] {
        if !schema_object_exists(conn, "index", index)? {
            conn.execute_batch(declared_sql("index", index)?)?;
        }
    }

    // 1. Every card without a character becomes the sheet of one, keyed
    //    from its id. Never matched by name.
    let cards: Vec<SheetCard> = conn
        .prepare("SELECT id, project_id, name, created_at FROM character_cards WHERE character_id IS NULL ORDER BY id")?
        .query_map([], |r| Ok(SheetCard { id: r.get(0)?, project_id: r.get(1)?, name: r.get(2)?, created_at: r.get(3)? }))?
        .collect::<Result<_, _>>()?;
    for card in &cards {
        let sheet = sheet_for_card(card);
        insert_sheet_rows_on(conn, &sheet)?;
        conn.execute(
            "UPDATE character_cards SET character_id = ?2, phase_id = ?3 WHERE id = ?1",
            params![sheet.card_id, sheet.character_id, sheet.phase_id],
        )?;
        report.sheets.push(sheet);
    }

    // 2. Every speaker link becomes a project-scoped alias of its card's
    //    character, unless the tag already resolves to another character.
    if table_exists(conn, LEGACY_SPEAKER_LINK_TABLE)? {
        let links: Vec<LegacySpeakerLink> = conn
            .prepare(&format!("SELECT project_id, speaker, card_id FROM \"{LEGACY_SPEAKER_LINK_TABLE}\" ORDER BY project_id, speaker"))?
            .query_map([], |r| Ok(LegacySpeakerLink { project_id: r.get(0)?, speaker: r.get(1)?, card_id: r.get(2)? }))?
            .collect::<Result<_, _>>()?;
        let plan = convert_links_on(conn, &links)?;
        report.aliases = plan.0;
        report.skipped_links = plan.1;
        conn.execute_batch(&format!("DROP TABLE \"{LEGACY_SPEAKER_LINK_TABLE}\";"))?;
        report.link_table_dropped = true;
    }

    // 3. A translation memory may be a client TM.
    if let Some(rows) = widen_tm_type_check(conn)? {
        report.tm_table_rebuilt = true;
        report.tm_rows = rows;
    } else if table_exists(conn, "translation_memories")? {
        report.tm_rows = conn.query_row("SELECT COUNT(*) FROM translation_memories", [], |r| r.get(0))?;
    }

    let json = serde_json::to_string(&report).map_err(|e| MigrationError::MigrationFailed(V11, e.to_string()))?;
    conn.execute(
        "INSERT OR IGNORE INTO schema_migration_reports (version, from_version, created_at, report_json, report_text)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![V11, from_version, report.created_at, json, report.to_text(None)],
    )?;
    Ok(report)
}

/// Convert speaker links into aliases on a live database, with
/// [`plan_link_aliases`]: the migration's conversion, which the old-archive
/// reader shares. Inserts the aliases (and links each character into the
/// project it is now named in) and returns what was planned and skipped.
pub(crate) fn convert_links_on(conn: &Connection, links: &[LegacySpeakerLink]) -> MigrationResult<(Vec<PlannedAlias>, Vec<SkippedLink>)> {
    let card_character = |card: &str| -> Option<String> {
        conn.query_row("SELECT character_id FROM character_cards WHERE id = ?1", [card], |r| r.get::<_, Option<String>>(0))
            .optional()
            .ok()
            .flatten()
            .flatten()
    };
    let card_created = |card: &str| -> Option<String> {
        conn.query_row("SELECT created_at FROM character_cards WHERE id = ?1", [card], |r| r.get(0)).optional().ok().flatten()
    };
    let plan = plan_link_aliases(links, card_created, card_character, |project, tag| {
        card_sheet::alias_character_on(conn, project, tag).ok().flatten()
    });
    for alias in &plan.aliases {
        let project_exists: bool =
            conn.query_row("SELECT EXISTS(SELECT 1 FROM projects WHERE id = ?1)", [&alias.project_id], |r| r.get(0))?;
        if !project_exists {
            continue;
        }
        insert_planned_alias_on(conn, alias)?;
        conn.execute(
            "INSERT OR IGNORE INTO project_characters (project_id, character_id, default_phase_id) VALUES (?1, ?2, NULL)",
            params![alias.project_id, alias.character_id],
        )?;
    }
    Ok((plan.aliases, plan.skipped))
}

#[cfg(test)]
#[path = "migration_v11_tests.rs"]
mod migration_v11_tests;
