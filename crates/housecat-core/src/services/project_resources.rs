//! The memories a project has, as operations rather than as a settings blob.
//!
//! # One authority
//!
//! Two mechanisms used to describe the same relationship. `project_tm_links`
//! is a real relation with an index that already travels in the archive;
//! `ProjectSettings.tm_ids` is a JSON array inside `projects.settings` that
//! the whole frontend reads. Neither was authoritative: the table had no
//! writer outside tests, and the array cannot express `priority` or
//! `read_only`. A read-only memory is a policy the product must be able to
//! state, and a JSON array of ids has nowhere to put it.
//!
//! **`project_tm_links` wins.** `settings.tm_ids` is retained as a *derived
//! mirror* for wire compatibility with a frontend that reads it
//! (`EditorView`, `TMPanel`, `ProjectSettingsView`, `PreTranslationDialog`),
//! written only by this module, in the same transaction as the links it
//! mirrors, and never read as a source of truth in Rust. If the two ever
//! disagree, the links win: the next operation rewrites the mirror from them.
//!
//! # The operations
//!
//! [`link_tm`], [`unlink_tm`], [`set_tm_link`] and [`list_tm_links`] are the
//! whole surface, and the desktop command, the CLI subcommand and the MCP tool
//! are three thin front ends over them. Linking a memory that does not exist,
//! or linking one twice, fails by name rather than silently replacing a row —
//! `INSERT OR REPLACE` would quietly discard a `read_only` flag somebody set.
//!
//! # The same, for glossaries
//!
//! `project_glossary_links` versus `ProjectSettings.glossary_ids` was the
//! identical defect on the terminology side: the table had no writer outside
//! archive restore, and `services::qa` read the array. It resolves the same
//! way — **the table wins**, `settings.glossary_ids` is a derived mirror —
//! with one difference. `project_glossary_links` has `priority` and no
//! `read_only`, and none was added: a project has no write path into a
//! glossary, so there is nothing for such a flag to protect.
//!
//! [`link_glossary`], [`unlink_glossary`], [`set_glossary_link_priority`] and
//! [`list_glossary_links`] are that surface, and
//! [`project_glossary_ids`] is the one resolver every reader asks.

use rusqlite::{Connection, OptionalExtension, TransactionBehavior};
use uuid::Uuid;

use crate::db::glossary_repo::{self, ProjectGlossaryLink};
use crate::db::tm_repo::{self, ProjectTmLink};
use crate::db::{Commit, Database, DbError};

/// Errors from changing which memories a project has.
#[derive(Debug, thiserror::Error)]
pub enum ProjectResourceError {
    /// A pooled-connection failure.
    #[error(transparent)]
    Database(#[from] DbError),

    /// A raw SQLite failure on this module's own transaction.
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),

    /// The settings blob could not be read or written as JSON.
    #[error("project settings are not valid JSON: {0}")]
    Settings(#[from] serde_json::Error),

    /// No such project.
    #[error("Project {0} not found")]
    ProjectNotFound(Uuid),

    /// No such translation memory.
    #[error("Translation memory {0} not found")]
    TmNotFound(Uuid),

    /// The memory is already linked to this project.
    #[error("Translation memory {tm_id} is already linked to project {project_id}")]
    AlreadyLinked {
        /// The project.
        project_id: Uuid,
        /// The memory.
        tm_id: Uuid,
    },

    /// The memory is not linked to this project, so there is nothing to
    /// unlink or reflag.
    #[error("Translation memory {tm_id} is not linked to project {project_id}")]
    NotLinked {
        /// The project.
        project_id: Uuid,
        /// The memory.
        tm_id: Uuid,
    },

    /// No such glossary.
    #[error("Glossary {0} not found")]
    GlossaryNotFound(Uuid),

    /// The glossary is already linked to this project.
    #[error("Glossary {glossary_id} is already linked to project {project_id}")]
    GlossaryAlreadyLinked {
        /// The project.
        project_id: Uuid,
        /// The glossary.
        glossary_id: Uuid,
    },

    /// The glossary is not linked to this project, so there is nothing to
    /// unlink or reprioritise.
    #[error("Glossary {glossary_id} is not linked to project {project_id}")]
    GlossaryNotLinked {
        /// The project.
        project_id: Uuid,
        /// The glossary.
        glossary_id: Uuid,
    },
}

type Result<T> = std::result::Result<T, ProjectResourceError>;

// ============================================================
// Reads
// ============================================================

/// Every memory linked to a project, in priority order, with its type and its
/// `read_only` flag.
pub fn list_tm_links(db: &Database, project_id: &Uuid) -> Result<Vec<ProjectTmLink>> {
    let conn = db.get()?;
    require_project(&conn, project_id)?;
    Ok(tm_repo::list_project_tm_links(&conn, project_id)?)
}

/// The ids of a project's memories, in priority order.
///
/// **This is the one resolver.** Every reader — the match service, the
/// pre-translation path, the desktop command, the CLI and the MCP server —
/// asks this rather than reading a settings blob, so a memory linked through
/// any adapter is searched by all of them.
pub fn project_tm_ids(conn: &Connection, project_id: &Uuid) -> std::result::Result<Vec<Uuid>, DbError> {
    Ok(tm_repo::list_project_tm_links(conn, project_id)?
        .into_iter()
        .map(|link| link.tm_id)
        .collect())
}

// ============================================================
// Writes
// ============================================================

/// Link a memory to a project.
///
/// `priority` defaults to one past the highest priority already linked, so
/// linking without saying anything appends. `read_only` states that the
/// project may search the memory but must never write to it — which is what
/// `settings.tm_ids` could not say at all.
///
/// Fails with [`ProjectResourceError::AlreadyLinked`] rather than replacing an
/// existing row: replacing would silently discard a `read_only` flag.
pub fn link_tm(
    db: &Database,
    project_id: &Uuid,
    tm_id: &Uuid,
    priority: Option<i32>,
    read_only: bool,
) -> Result<Vec<ProjectTmLink>> {
    link_tm_with(db, project_id, tm_id, priority, read_only, Commit::Write)
}

/// [`link_tm`], kept or rolled back: with [`Commit::RollBack`] the same
/// checks and writes run and the transaction is dropped, so the links
/// returned are the ones the call would leave.
pub fn link_tm_with(
    db: &Database,
    project_id: &Uuid,
    tm_id: &Uuid,
    priority: Option<i32>,
    read_only: bool,
    commit: Commit,
) -> Result<Vec<ProjectTmLink>> {
    let mut conn = db.get()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    require_project(&tx, project_id)?;
    require_tm(&tx, tm_id)?;
    if tm_repo::find_tm_link(&tx, project_id, tm_id)?.is_some() {
        return Err(ProjectResourceError::AlreadyLinked {
            project_id: *project_id,
            tm_id: *tm_id,
        });
    }
    let priority = match priority {
        Some(explicit) => explicit,
        None => next_priority(&tx, project_id)?,
    };
    tx.execute(
        "INSERT INTO project_tm_links (project_id, tm_id, priority, read_only)
         VALUES (?1, ?2, ?3, ?4)",
        rusqlite::params![
            project_id.to_string(),
            tm_id.to_string(),
            priority,
            read_only as i64
        ],
    )?;
    let links = sync_mirror(&tx, project_id)?;
    commit.finish(tx)?;
    Ok(links)
}

/// Unlink a memory from a project. The memory itself is untouched: unlinking
/// is a statement about this project, not about the translator's corpus.
pub fn unlink_tm(db: &Database, project_id: &Uuid, tm_id: &Uuid) -> Result<Vec<ProjectTmLink>> {
    unlink_tm_with(db, project_id, tm_id, Commit::Write)
}

/// [`unlink_tm`], kept or rolled back: with [`Commit::RollBack`] the same
/// checks and writes run and the transaction is dropped, so the links
/// returned are the ones the call would leave.
pub fn unlink_tm_with(db: &Database, project_id: &Uuid, tm_id: &Uuid, commit: Commit) -> Result<Vec<ProjectTmLink>> {
    let mut conn = db.get()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    require_project(&tx, project_id)?;
    let removed = tx.execute(
        "DELETE FROM project_tm_links WHERE project_id = ?1 AND tm_id = ?2",
        rusqlite::params![project_id.to_string(), tm_id.to_string()],
    )?;
    if removed == 0 {
        return Err(ProjectResourceError::NotLinked {
            project_id: *project_id,
            tm_id: *tm_id,
        });
    }
    let links = sync_mirror(&tx, project_id)?;
    commit.finish(tx)?;
    Ok(links)
}

/// Change a link's flags. `None` for either field leaves it as it is, so
/// "make this memory read-only" does not have to restate its priority.
pub fn set_tm_link(
    db: &Database,
    project_id: &Uuid,
    tm_id: &Uuid,
    priority: Option<i32>,
    read_only: Option<bool>,
) -> Result<Vec<ProjectTmLink>> {
    set_tm_link_with(db, project_id, tm_id, priority, read_only, Commit::Write)
}

/// [`set_tm_link`], kept or rolled back: with [`Commit::RollBack`] the same
/// checks and writes run and the transaction is dropped, so the links
/// returned are the ones the call would leave.
pub fn set_tm_link_with(
    db: &Database,
    project_id: &Uuid,
    tm_id: &Uuid,
    priority: Option<i32>,
    read_only: Option<bool>,
    commit: Commit,
) -> Result<Vec<ProjectTmLink>> {
    let mut conn = db.get()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    require_project(&tx, project_id)?;
    let Some(current) = tm_repo::find_tm_link(&tx, project_id, tm_id)? else {
        return Err(ProjectResourceError::NotLinked {
            project_id: *project_id,
            tm_id: *tm_id,
        });
    };
    tx.execute(
        "UPDATE project_tm_links SET priority = ?3, read_only = ?4
         WHERE project_id = ?1 AND tm_id = ?2",
        rusqlite::params![
            project_id.to_string(),
            tm_id.to_string(),
            priority.unwrap_or(current.priority),
            read_only.unwrap_or(current.read_only) as i64
        ],
    )?;
    let links = sync_mirror(&tx, project_id)?;
    commit.finish(tx)?;
    Ok(links)
}

// ============================================================
// The mirror
// ============================================================

/// Rewrite `settings.tm_ids` from the links, on the caller's transaction.
///
/// Called by every write above, in the same transaction as the link change,
/// so the frontend that reads the blob can never observe the two disagreeing.
/// Every other key of the settings object is preserved untouched: this writes
/// one field of somebody else's JSON, it does not round-trip the whole thing
/// through a Rust struct that would drop what it does not know about.
pub(crate) fn sync_mirror(conn: &Connection, project_id: &Uuid) -> Result<Vec<ProjectTmLink>> {
    let links = tm_repo::list_project_tm_links(conn, project_id)?;
    let mirror = serde_json::Value::from(
        links
            .iter()
            .map(|link| serde_json::Value::from(link.tm_id.to_string()))
            .collect::<Vec<_>>(),
    );
    write_settings_field(conn, project_id, "tm_ids", mirror)?;
    Ok(links)
}

/// Write one field of a project's settings blob, preserving every other key.
///
/// Shared by both mirrors. This writes one field of somebody else's JSON; it
/// does not round-trip the whole thing through a Rust struct that would drop
/// what it does not know about.
fn write_settings_field(
    conn: &Connection,
    project_id: &Uuid,
    field: &str,
    value: serde_json::Value,
) -> Result<()> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT settings FROM projects WHERE id = ?",
            [project_id.to_string()],
            |row| row.get(0),
        )
        .optional()?;
    let Some(raw) = raw else {
        return Err(ProjectResourceError::ProjectNotFound(*project_id));
    };
    let mut settings: serde_json::Value = if raw.trim().is_empty() {
        serde_json::json!({})
    } else {
        serde_json::from_str(&raw)?
    };
    if !settings.is_object() {
        settings = serde_json::json!({});
    }
    settings
        .as_object_mut()
        .expect("settings was just forced to an object")
        .insert(field.to_string(), value);
    conn.execute(
        "UPDATE projects SET settings = ?2 WHERE id = ?1",
        rusqlite::params![project_id.to_string(), settings.to_string()],
    )?;
    Ok(())
}

// ============================================================
// Glossaries: the same authority, one column lighter
// ============================================================

/// Every glossary linked to a project, in priority order, with its name.
pub fn list_glossary_links(
    db: &Database,
    project_id: &Uuid,
) -> Result<Vec<ProjectGlossaryLink>> {
    let conn = db.get()?;
    require_project(&conn, project_id)?;
    Ok(glossary_repo::list_project_glossary_links(
        &conn, project_id,
    )?)
}

/// The ids of a project's glossaries, in priority order.
///
/// **This is the one resolver.** `services::terminology` builds every snapshot
/// from it and `services::qa` scopes every terminology rule by it, so a
/// glossary linked through any adapter is recognized by all of them.
///
/// Priority is precedence, not membership: every linked glossary is searched.
/// What the order decides is which entry the product *presents* when two
/// glossaries define the same source term — see
/// `services::terminology::project_recognition`.
pub fn project_glossary_ids(
    conn: &Connection,
    project_id: &Uuid,
) -> std::result::Result<Vec<Uuid>, DbError> {
    Ok(glossary_repo::list_project_glossary_links(conn, project_id)?
        .into_iter()
        .map(|link| link.glossary_id)
        .collect())
}

/// Link a glossary to a project.
///
/// `priority` defaults to one past the highest already linked, so linking
/// without saying anything appends — which is exactly what the settings array
/// meant, and now says.
///
/// Fails with [`ProjectResourceError::GlossaryAlreadyLinked`] rather than
/// replacing an existing row: replacing would silently discard a priority
/// somebody chose.
pub fn link_glossary(
    db: &Database,
    project_id: &Uuid,
    glossary_id: &Uuid,
    priority: Option<i32>,
) -> Result<Vec<ProjectGlossaryLink>> {
    link_glossary_with(db, project_id, glossary_id, priority, Commit::Write)
}

/// [`link_glossary`], kept or rolled back: with [`Commit::RollBack`] the same
/// checks and writes run and the transaction is dropped, so the links
/// returned are the ones the call would leave.
pub fn link_glossary_with(
    db: &Database,
    project_id: &Uuid,
    glossary_id: &Uuid,
    priority: Option<i32>,
    commit: Commit,
) -> Result<Vec<ProjectGlossaryLink>> {
    let mut conn = db.get()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    require_project(&tx, project_id)?;
    require_glossary(&tx, glossary_id)?;
    if glossary_repo::find_glossary_link(&tx, project_id, glossary_id)?.is_some() {
        return Err(ProjectResourceError::GlossaryAlreadyLinked {
            project_id: *project_id,
            glossary_id: *glossary_id,
        });
    }
    let priority = match priority {
        Some(explicit) => explicit,
        None => next_glossary_priority(&tx, project_id)?,
    };
    tx.execute(
        "INSERT INTO project_glossary_links (project_id, glossary_id, priority)
         VALUES (?1, ?2, ?3)",
        rusqlite::params![project_id.to_string(), glossary_id.to_string(), priority],
    )?;
    let links = sync_glossary_mirror(&tx, project_id)?;
    commit.finish(tx)?;
    Ok(links)
}

/// Unlink a glossary from a project. The glossary itself is untouched:
/// unlinking is a statement about this project, not about the terminology.
pub fn unlink_glossary(
    db: &Database,
    project_id: &Uuid,
    glossary_id: &Uuid,
) -> Result<Vec<ProjectGlossaryLink>> {
    unlink_glossary_with(db, project_id, glossary_id, Commit::Write)
}

/// [`unlink_glossary`], kept or rolled back: with [`Commit::RollBack`] the same
/// checks and writes run and the transaction is dropped, so the links
/// returned are the ones the call would leave.
pub fn unlink_glossary_with(
    db: &Database,
    project_id: &Uuid,
    glossary_id: &Uuid,
    commit: Commit,
) -> Result<Vec<ProjectGlossaryLink>> {
    let mut conn = db.get()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    require_project(&tx, project_id)?;
    let removed = tx.execute(
        "DELETE FROM project_glossary_links WHERE project_id = ?1 AND glossary_id = ?2",
        rusqlite::params![project_id.to_string(), glossary_id.to_string()],
    )?;
    if removed == 0 {
        return Err(ProjectResourceError::GlossaryNotLinked {
            project_id: *project_id,
            glossary_id: *glossary_id,
        });
    }
    let links = sync_glossary_mirror(&tx, project_id)?;
    commit.finish(tx)?;
    Ok(links)
}

/// Change a link's priority — the whole of what a glossary link can say.
///
/// There is no second field to leave alone here, so this takes the priority
/// rather than an `Option`: "reprioritise, but to nothing in particular" is
/// not an operation.
pub fn set_glossary_link_priority(
    db: &Database,
    project_id: &Uuid,
    glossary_id: &Uuid,
    priority: i32,
) -> Result<Vec<ProjectGlossaryLink>> {
    set_glossary_link_priority_with(db, project_id, glossary_id, priority, Commit::Write)
}

/// [`set_glossary_link_priority`], kept or rolled back: with [`Commit::RollBack`] the same
/// checks and writes run and the transaction is dropped, so the links
/// returned are the ones the call would leave.
pub fn set_glossary_link_priority_with(
    db: &Database,
    project_id: &Uuid,
    glossary_id: &Uuid,
    priority: i32,
    commit: Commit,
) -> Result<Vec<ProjectGlossaryLink>> {
    let mut conn = db.get()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    require_project(&tx, project_id)?;
    if glossary_repo::find_glossary_link(&tx, project_id, glossary_id)?.is_none() {
        return Err(ProjectResourceError::GlossaryNotLinked {
            project_id: *project_id,
            glossary_id: *glossary_id,
        });
    }
    tx.execute(
        "UPDATE project_glossary_links SET priority = ?3
         WHERE project_id = ?1 AND glossary_id = ?2",
        rusqlite::params![project_id.to_string(), glossary_id.to_string(), priority],
    )?;
    let links = sync_glossary_mirror(&tx, project_id)?;
    commit.finish(tx)?;
    Ok(links)
}

/// Rewrite `settings.glossary_ids` from the links, on the caller's
/// transaction.
///
/// The same discipline as [`sync_mirror`]: called by every write above in the
/// same transaction as the link change, every other key of the settings object
/// preserved untouched, and the links win if the two ever disagree.
pub(crate) fn sync_glossary_mirror(
    conn: &Connection,
    project_id: &Uuid,
) -> Result<Vec<ProjectGlossaryLink>> {
    let links = glossary_repo::list_project_glossary_links(conn, project_id)?;
    let mirror = serde_json::Value::from(
        links
            .iter()
            .map(|link| serde_json::Value::from(link.glossary_id.to_string()))
            .collect::<Vec<_>>(),
    );
    write_settings_field(conn, project_id, "glossary_ids", mirror)?;
    Ok(links)
}

// ============================================================
// Small shared reads
// ============================================================

fn require_project(conn: &Connection, project_id: &Uuid) -> Result<()> {
    let exists: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM projects WHERE id = ?)",
        [project_id.to_string()],
        |row| row.get(0),
    )?;
    if exists {
        Ok(())
    } else {
        Err(ProjectResourceError::ProjectNotFound(*project_id))
    }
}

fn require_tm(conn: &Connection, tm_id: &Uuid) -> Result<()> {
    let exists: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM translation_memories WHERE id = ?)",
        [tm_id.to_string()],
        |row| row.get(0),
    )?;
    if exists {
        Ok(())
    } else {
        Err(ProjectResourceError::TmNotFound(*tm_id))
    }
}

fn require_glossary(conn: &Connection, glossary_id: &Uuid) -> Result<()> {
    let exists: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM glossaries WHERE id = ?)",
        [glossary_id.to_string()],
        |row| row.get(0),
    )?;
    if exists {
        Ok(())
    } else {
        Err(ProjectResourceError::GlossaryNotFound(*glossary_id))
    }
}

fn next_glossary_priority(conn: &Connection, project_id: &Uuid) -> Result<i32> {
    let highest: Option<i32> = conn.query_row(
        "SELECT MAX(priority) FROM project_glossary_links WHERE project_id = ?",
        [project_id.to_string()],
        |row| row.get(0),
    )?;
    Ok(highest.map_or(0, |value| value.saturating_add(1)))
}

fn next_priority(conn: &Connection, project_id: &Uuid) -> Result<i32> {
    let highest: Option<i32> = conn.query_row(
        "SELECT MAX(priority) FROM project_tm_links WHERE project_id = ?",
        [project_id.to_string()],
        |row| row.get(0),
    )?;
    Ok(highest.map_or(0, |value| value.saturating_add(1)))
}

#[cfg(test)]
#[path = "project_resources_tests.rs"]
mod tests;
