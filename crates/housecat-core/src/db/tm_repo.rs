//! Translation Memory repository
//!
//! [`TmRepository`] borrows the pool and takes a fresh connection per call.
//! The free functions at the bottom ([`find_tm`], [`insert_tu`],
//! [`find_confirmed_tu`], [`is_tm_linked`]) take a `&Connection` instead, so
//! a service that already holds a transaction can read and write on *that*
//! transaction — the shape [`super::OperationRepository`] uses. The pooled
//! methods delegate to them; there is one INSERT statement, not two.

use rusqlite::{params, Connection, OptionalExtension, Row};
use uuid::Uuid;

use crate::models::{
    LanguageCode, TmType, TranslationMemory, TranslationUnit, TuMetadata,
};

use super::{Database, DbResult};

/// Property key under which a confirm-written unit records the segment it
/// came from. See `services::tm_write::confirm_to_tm_in_tx`.
pub const CONFIRM_SEGMENT_ID_KEY: &str = "confirm.segment_id";
/// Property key for the segment revision the unit was confirmed at.
pub const CONFIRM_REVISION_KEY: &str = "confirm.revision";
/// Property key for the operation that performed the confirm.
pub const CONFIRM_OPERATION_ID_KEY: &str = "confirm.operation_id";
/// Property key for the file the confirmed segment belonged to.
pub const CONFIRM_FILE_ID_KEY: &str = "confirm.file_id";

/// TM Repository for database operations
pub struct TmRepository<'a> {
    db: &'a Database,
}

impl<'a> TmRepository<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    // =========================================================
    // Translation Memory CRUD
    // =========================================================

    /// Create a new TM
    pub fn create_tm(&self, tm: &TranslationMemory) -> DbResult<()> {
        let conn = self.db.get()?;
        conn.execute(
            r#"
            INSERT INTO translation_memories 
            (id, name, description, tm_type, source_lang, target_lang, created_at, modified_at, entry_count, client_id)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
            params![
                tm.id.to_string(),
                tm.name,
                tm.description,
                tm_type_to_str(&tm.tm_type),
                tm.source_lang.as_str(),
                tm.target_lang.as_str(),
                tm.created_at.to_rfc3339(),
                tm.modified_at.to_rfc3339(),
                tm.entry_count,
                tm.client_id.map(|id| id.to_string()),
            ],
        )?;
        Ok(())
    }

    /// Get TM by ID
    pub fn get_tm(&self, id: &Uuid) -> DbResult<Option<TranslationMemory>> {
        let conn = self.db.get()?;
        find_tm(&conn, id)
    }

    /// Read a complete memory and its units from one SQLite read snapshot.
    /// Export must not use fuzzy-search candidate limits or language filters.
    pub fn export_snapshot(
        &self,
        id: &Uuid,
    ) -> DbResult<Option<(TranslationMemory, Vec<TranslationUnit>)>> {
        let mut conn = self.db.get()?;
        let tx = conn.transaction()?;
        let tm = tx
            .query_row(
                "SELECT * FROM translation_memories WHERE id = ?",
                [id.to_string()],
                Self::row_to_tm,
            )
            .optional()?;
        let Some(tm) = tm else { return Ok(None) };
        let units = {
            let mut stmt = tx.prepare(
                "SELECT * FROM translation_units WHERE tm_id = ? ORDER BY id",
            )?;
            let rows = stmt.query_map([id.to_string()], Self::row_to_export_tu)?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        tx.commit()?;
        Ok(Some((tm, units)))
    }

    /// List all TMs
    pub fn list_tms(&self) -> DbResult<Vec<TranslationMemory>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare("SELECT * FROM translation_memories ORDER BY name")?;
        let tms = stmt
            .query_map([], Self::row_to_tm)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(tms)
    }

    /// List TMs by type
    pub fn list_tms_by_type(&self, tm_type: TmType) -> DbResult<Vec<TranslationMemory>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare(
            "SELECT * FROM translation_memories WHERE tm_type = ? ORDER BY name",
        )?;
        let tms = stmt
            .query_map([tm_type_to_str(&tm_type)], Self::row_to_tm)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(tms)
    }

    /// Update TM
    pub fn update_tm(&self, tm: &TranslationMemory) -> DbResult<()> {
        let conn = self.db.get()?;
        conn.execute(
            r#"
            UPDATE translation_memories 
            SET name = ?, description = ?, modified_at = ?, entry_count = ?
            WHERE id = ?
            "#,
            params![
                tm.name,
                tm.description,
                tm.modified_at.to_rfc3339(),
                tm.entry_count,
                tm.id.to_string(),
            ],
        )?;
        Ok(())
    }

    /// Delete TM
    pub fn delete_tm(&self, id: &Uuid) -> DbResult<()> {
        let conn = self.db.get()?;
        conn.execute(
            "DELETE FROM translation_memories WHERE id = ?",
            [id.to_string()],
        )?;
        Ok(())
    }

    // =========================================================
    // Translation Unit CRUD
    // =========================================================

    /// Add a TU to TM
    pub fn add_tu(&self, tu: &TranslationUnit) -> DbResult<()> {
        let conn = self.db.get()?;
        insert_tu(&conn, tu)
    }

    /// Get TU by ID
    pub fn get_tu(&self, id: &Uuid) -> DbResult<Option<TranslationUnit>> {
        let conn = self.db.get()?;
        let result = conn
            .query_row(
                "SELECT * FROM translation_units WHERE id = ?",
                [id.to_string()],
                Self::row_to_tu,
            )
            .optional()?;
        Ok(result)
    }

    /// Find exact matches by hash
    pub fn find_by_hash(
        &self,
        tm_ids: &[Uuid],
        source_hash: u64,
        source_lang: &str,
        target_lang: &str,
    ) -> DbResult<Vec<TranslationUnit>> {
        if tm_ids.is_empty() {
            return Ok(Vec::new());
        }

        let conn = self.db.get()?;
        let placeholders = tm_ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
        let sql = format!(
            r#"
            SELECT * FROM translation_units 
            WHERE tm_id IN ({placeholders}) AND source_hash = ? AND source_lang = ? AND target_lang = ?
            ORDER BY usage_count DESC, modified_at DESC
            "#
        );

        let mut stmt = conn.prepare(&sql)?;
        
        let mut params: Vec<Box<dyn rusqlite::ToSql>> = tm_ids
            .iter()
            .map(|id| Box::new(id.to_string()) as Box<dyn rusqlite::ToSql>)
            .collect();
        params.push(Box::new(source_hash as i64));
        params.push(Box::new(source_lang.to_string()));
        params.push(Box::new(target_lang.to_string()));

        let param_refs: Vec<&dyn rusqlite::ToSql> = params.iter().map(|p| p.as_ref()).collect();
        
        let tus = stmt
            .query_map(param_refs.as_slice(), Self::row_to_tu)?
            .collect::<Result<Vec<_>, _>>()?;
        
        Ok(tus)
    }

    /// Find context matches (101%)
    pub fn find_by_context_hash(
        &self,
        tm_ids: &[Uuid],
        source_hash: u64,
        context_prev_hash: u64,
        source_lang: &str,
        target_lang: &str,
    ) -> DbResult<Vec<TranslationUnit>> {
        if tm_ids.is_empty() {
            return Ok(Vec::new());
        }

        let conn = self.db.get()?;
        let placeholders = tm_ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
        let sql = format!(
            r#"
            SELECT * FROM translation_units 
            WHERE tm_id IN ({placeholders}) AND source_hash = ? AND context_prev_hash = ?
                  AND source_lang = ? AND target_lang = ?
            ORDER BY usage_count DESC, modified_at DESC
            "#
        );

        let mut stmt = conn.prepare(&sql)?;
        
        let mut params: Vec<Box<dyn rusqlite::ToSql>> = tm_ids
            .iter()
            .map(|id| Box::new(id.to_string()) as Box<dyn rusqlite::ToSql>)
            .collect();
        params.push(Box::new(source_hash as i64));
        params.push(Box::new(context_prev_hash as i64));
        params.push(Box::new(source_lang.to_string()));
        params.push(Box::new(target_lang.to_string()));

        let param_refs: Vec<&dyn rusqlite::ToSql> = params.iter().map(|p| p.as_ref()).collect();
        
        let tus = stmt
            .query_map(param_refs.as_slice(), Self::row_to_tu)?
            .collect::<Result<Vec<_>, _>>()?;
        
        Ok(tus)
    }

    /// Concordance search (full-text)
    pub fn concordance_search(
        &self,
        tm_ids: &[Uuid],
        query: &str,
        source_lang: &str,
        target_lang: &str,
        limit: usize,
    ) -> DbResult<Vec<TranslationUnit>> {
        if tm_ids.is_empty() || query.is_empty() {
            return Ok(Vec::new());
        }

        let conn = self.db.get()?;
        let placeholders = tm_ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
        
        // FTS5 search
        let sql = format!(
            r#"
            SELECT tu.* FROM translation_units tu
            JOIN tu_fts ON tu.rowid = tu_fts.rowid
            WHERE tu.tm_id IN ({placeholders}) AND tu.source_lang = ? AND tu.target_lang = ?
                  AND tu_fts MATCH ?
            ORDER BY rank
            LIMIT ?
            "#
        );

        let mut stmt = conn.prepare(&sql)?;
        
        let mut params: Vec<Box<dyn rusqlite::ToSql>> = tm_ids
            .iter()
            .map(|id| Box::new(id.to_string()) as Box<dyn rusqlite::ToSql>)
            .collect();
        params.push(Box::new(source_lang.to_string()));
        params.push(Box::new(target_lang.to_string()));
        params.push(Box::new(format!("\"{}\"", query.replace('"', "\"\"")))); // FTS query
        params.push(Box::new(limit as i64));

        let param_refs: Vec<&dyn rusqlite::ToSql> = params.iter().map(|p| p.as_ref()).collect();
        
        let tus = stmt
            .query_map(param_refs.as_slice(), Self::row_to_tu)?
            .collect::<Result<Vec<_>, _>>()?;
        
        Ok(tus)
    }

    /// Get all TUs for fuzzy matching (paginated)
    pub fn get_tus_for_fuzzy(
        &self,
        tm_ids: &[Uuid],
        source_lang: &str,
        target_lang: &str,
        offset: usize,
        limit: usize,
    ) -> DbResult<Vec<TranslationUnit>> {
        if tm_ids.is_empty() {
            return Ok(Vec::new());
        }

        let conn = self.db.get()?;
        let placeholders = tm_ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
        let sql = format!(
            r#"
            SELECT * FROM translation_units 
            WHERE tm_id IN ({placeholders}) AND source_lang = ? AND target_lang = ?
            ORDER BY id
            LIMIT ? OFFSET ?
            "#
        );

        let mut stmt = conn.prepare(&sql)?;
        
        let mut params: Vec<Box<dyn rusqlite::ToSql>> = tm_ids
            .iter()
            .map(|id| Box::new(id.to_string()) as Box<dyn rusqlite::ToSql>)
            .collect();
        params.push(Box::new(source_lang.to_string()));
        params.push(Box::new(target_lang.to_string()));
        params.push(Box::new(limit as i64));
        params.push(Box::new(offset as i64));

        let param_refs: Vec<&dyn rusqlite::ToSql> = params.iter().map(|p| p.as_ref()).collect();
        
        let tus = stmt
            .query_map(param_refs.as_slice(), Self::row_to_tu)?
            .collect::<Result<Vec<_>, _>>()?;
        
        Ok(tus)
    }

    /// Update TU
    pub fn update_tu(&self, tu: &TranslationUnit) -> DbResult<()> {
        let conn = self.db.get()?;
        let metadata_json = serde_json::to_string(&tu.metadata).unwrap_or_default();
        
        conn.execute(
            r#"
            UPDATE translation_units 
            SET target = ?, source_normalized = ?, source_hash = ?, context_prev = ?, context_next = ?,
                context_prev_hash = ?, modified_at = ?, last_used_at = ?, usage_count = ?, quality = ?, metadata = ?
            WHERE id = ?
            "#,
            params![
                tu.target,
                tu.source_normalized,
                tu.source_hash as i64,
                tu.context_prev,
                tu.context_next,
                tu.context_prev_hash.map(|h| h as i64),
                tu.modified_at.to_rfc3339(),
                tu.last_used_at.map(|dt| dt.to_rfc3339()),
                tu.usage_count,
                tu.quality,
                metadata_json,
                tu.id.to_string(),
            ],
        )?;
        Ok(())
    }

    /// Record TU usage
    pub fn record_tu_usage(&self, id: &Uuid) -> DbResult<()> {
        let conn = self.db.get()?;
        conn.execute(
            r#"
            UPDATE translation_units 
            SET usage_count = usage_count + 1, last_used_at = strftime('%Y-%m-%dT%H:%M:%SZ','now')
            WHERE id = ?
            "#,
            [id.to_string()],
        )?;
        Ok(())
    }

    /// Delete TU
    pub fn delete_tu(&self, id: &Uuid) -> DbResult<()> {
        let conn = self.db.get()?;
        
        // Get tm_id first
        let tm_id: String = conn.query_row(
            "SELECT tm_id FROM translation_units WHERE id = ?",
            [id.to_string()],
            |row| row.get(0),
        )?;
        
        conn.execute(
            "DELETE FROM translation_units WHERE id = ?",
            [id.to_string()],
        )?;

        // Update TM entry count
        conn.execute(
            "UPDATE translation_memories SET entry_count = entry_count - 1, modified_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = ?",
            [tm_id],
        )?;

        Ok(())
    }

    /// Bulk insert TUs (for import), in one transaction.
    ///
    /// The statement loop lives in [`insert_tus`]; this is that function on a
    /// pooled connection with a transaction of its own. A service that
    /// already holds a transaction calls [`insert_tus`] directly so the
    /// import commits with whatever else that transaction is doing.
    pub fn bulk_insert_tus(&self, tus: &[TranslationUnit]) -> DbResult<usize> {
        if tus.is_empty() {
            return Ok(0);
        }

        let mut conn = self.db.get()?;
        let tx = conn.transaction()?;
        let inserted = insert_tus(&tx, tus)?;
        tx.commit()?;
        Ok(inserted)
    }

    // =========================================================
    // Helper functions
    // =========================================================

    fn row_to_tm(row: &Row) -> rusqlite::Result<TranslationMemory> {
        Ok(TranslationMemory {
            id: Uuid::parse_str(&row.get::<_, String>(0)?).unwrap(),
            name: row.get(1)?,
            description: row.get(2)?,
            tm_type: str_to_tm_type(&row.get::<_, String>(3)?),
            source_lang: LanguageCode::new_unchecked(&row.get::<_, String>(4)?),
            target_lang: LanguageCode::new_unchecked(&row.get::<_, String>(5)?),
            created_at: crate::db::parse_datetime(&row.get::<_, String>(6)?),
            modified_at: crate::db::parse_datetime(&row.get::<_, String>(7)?),
            entry_count: row.get::<_, i64>(8)? as u32,
            client_id: row
                .get::<_, Option<String>>(9)?
                .and_then(|s| Uuid::parse_str(&s).ok()),
        })
    }

    fn row_to_export_tu(row: &Row) -> rusqlite::Result<TranslationUnit> {
        let raw: Option<String> = row.get("metadata")?;
        let metadata = raw.map(|raw| {
            serde_json::from_str(&raw).and_then(TuMetadata::from_preserved_json)
        }).transpose().map_err(|error| rusqlite::Error::FromSqlConversionFailure(
            18, rusqlite::types::Type::Text, Box::new(error),
        ))?.unwrap_or_default();
        let mut unit = Self::row_to_tu(row)?;
        unit.metadata = metadata;
        Ok(unit)
    }

    fn row_to_tu(row: &Row) -> rusqlite::Result<TranslationUnit> {
        let metadata: TuMetadata = row
            .get::<_, Option<String>>(18)?
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        Ok(TranslationUnit {
            id: Uuid::parse_str(&row.get::<_, String>(0)?).unwrap(),
            tm_id: Uuid::parse_str(&row.get::<_, String>(1)?).unwrap(),
            source_lang: LanguageCode::new_unchecked(&row.get::<_, String>(2)?),
            target_lang: LanguageCode::new_unchecked(&row.get::<_, String>(3)?),
            source: row.get(4)?,
            target: row.get(5)?,
            source_normalized: row.get(6)?,
            source_hash: row.get::<_, i64>(7)? as u64,
            context_prev: row.get(8)?,
            context_next: row.get(9)?,
            context_prev_hash: row.get::<_, Option<i64>>(10)?.map(|h| h as u64),
            created_at: crate::db::parse_datetime(&row.get::<_, String>(11)?),
            modified_at: crate::db::parse_datetime(&row.get::<_, String>(12)?),
            last_used_at: crate::db::parse_datetime_opt(
                row.get::<_, Option<String>>(13)?.as_deref(),
            ),
            usage_count: row.get::<_, i64>(14)? as u32,
            created_by: row.get(15)?,
            origin: row.get(16)?,
            quality: row.get::<_, Option<i64>>(17)?.map(|q| q as u8),
            metadata,
            // Read by name: the surrounding reads are positional, but these two
            // were appended by a migration on existing databases and there is
            // no reason to depend on where they landed.
            voice_character_key: row.get("voice_character_key")?,
            voice_phase_key: row.get("voice_phase_key")?,
        })
    }
}

// =============================================================
// Connection-scoped path
// =============================================================
//
// These take whatever connection the caller holds — a `Transaction` derefs
// to `Connection` — and never fetch one from the pool. That is the whole
// point: a caller mid-transaction gets its reads and writes on that
// transaction, and a rollback takes them with it.

/// Load a memory on the given connection.
pub fn find_tm(conn: &Connection, id: &Uuid) -> DbResult<Option<TranslationMemory>> {
    let result = conn
        .query_row(
            "SELECT * FROM translation_memories WHERE id = ?",
            [id.to_string()],
            TmRepository::row_to_tm,
        )
        .optional()?;
    Ok(result)
}

/// Whether `project_tm_links` records `tm_id` as a resource of `project_id`.
pub fn is_tm_linked(conn: &Connection, project_id: &Uuid, tm_id: &Uuid) -> DbResult<bool> {
    let linked: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM project_tm_links WHERE project_id = ? AND tm_id = ?)",
        params![project_id.to_string(), tm_id.to_string()],
        |row| row.get(0),
    )?;
    Ok(linked)
}

/// One row of `project_tm_links`, as far as a writer needs to know it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TmLink {
    /// Search priority.
    pub priority: i32,
    /// The project may read this memory but must not write to it.
    pub read_only: bool,
}

/// The `project_tm_links` row for `(project_id, tm_id)`, if any — so a
/// caller can tell "not linked" from "linked read-only".
pub fn find_tm_link(
    conn: &Connection,
    project_id: &Uuid,
    tm_id: &Uuid,
) -> DbResult<Option<TmLink>> {
    let link = conn
        .query_row(
            "SELECT priority, read_only FROM project_tm_links WHERE project_id = ? AND tm_id = ?",
            params![project_id.to_string(), tm_id.to_string()],
            |row| {
                Ok(TmLink {
                    priority: row.get(0)?,
                    read_only: row.get::<_, i64>(1)? != 0,
                })
            },
        )
        .optional()?;
    Ok(link)
}

/// One `project_tm_links` row together with the type of the memory it points
/// at — everything a caller needs to decide whether the project may *write*
/// to that memory.
///
/// [`super::ProjectRepository::get_linked_tm_ids`] returns only the ids,
/// discarding `priority` and `read_only`, so no caller outside
/// `confirm_to_tm_in_tx` could see the read-only flag at all. This is the
/// adjacent read that can.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProjectTmLink {
    /// The linked memory.
    pub tm_id: Uuid,
    /// Search priority; lower sorts first.
    pub priority: i32,
    /// The project may read this memory but must not write to it.
    pub read_only: bool,
    /// What kind of memory it is. A Master or Reference memory is never a
    /// write destination however the link is flagged.
    pub tm_type: TmType,
}

/// Every memory linked to `project_id`, in priority order, with its type and
/// its read-only flag, on the given connection.
///
/// Ordered by `(priority, tm_id)` so the choice a caller makes from this list
/// is deterministic when two links share a priority.
pub fn list_project_tm_links(
    conn: &Connection,
    project_id: &Uuid,
) -> DbResult<Vec<ProjectTmLink>> {
    let mut stmt = conn.prepare(
        r#"
        SELECT l.tm_id, l.priority, l.read_only, m.tm_type
        FROM project_tm_links l
        JOIN translation_memories m ON m.id = l.tm_id
        WHERE l.project_id = ?
        ORDER BY l.priority, l.tm_id
        "#,
    )?;
    let links = stmt
        .query_map([project_id.to_string()], |row| {
            let tm_id: String = row.get(0)?;
            let tm_type: String = row.get(3)?;
            Ok(ProjectTmLink {
                tm_id: Uuid::parse_str(&tm_id).unwrap_or_else(|_| Uuid::nil()),
                priority: row.get(1)?,
                read_only: row.get::<_, i64>(2)? != 0,
                tm_type: str_to_tm_type(&tm_type),
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(links)
}

/// Record that a unit was used, on the given connection.
///
/// [`TmRepository::record_tu_usage`] is this on a pooled connection. A caller
/// that already holds a transaction must use this one: taking a second
/// connection from the pool to bump a counter would deadlock against its own
/// write lock, and would also commit the usage separately from the edit that
/// caused it.
///
/// `usage_count` is in the `ORDER BY` of both retrieval queries, so until
/// something incremented it the ordering term was dead: every unit sorted as
/// though it had never been used.
pub fn record_tu_usage(conn: &Connection, id: &Uuid) -> DbResult<()> {
    conn.execute(
        r#"
        UPDATE translation_units
        SET usage_count = usage_count + 1,
            last_used_at = strftime('%Y-%m-%dT%H:%M:%SZ','now')
        WHERE id = ?
        "#,
        [id.to_string()],
    )?;
    Ok(())
}

/// Insert one unit and bump its memory's entry count, on the given
/// connection. [`TmRepository::add_tu`] is this on a pooled connection.
pub fn insert_tu(conn: &Connection, tu: &TranslationUnit) -> DbResult<()> {
    let metadata_json = serde_json::to_string(&tu.metadata).unwrap_or_default();

    conn.execute(
        r#"
        INSERT INTO translation_units
        (id, tm_id, source_lang, target_lang, source, target, source_normalized, source_hash,
         context_prev, context_next, context_prev_hash, created_at, modified_at, last_used_at,
         usage_count, created_by, origin, quality, metadata,
         voice_character_key, voice_phase_key)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        "#,
        params![
            tu.id.to_string(),
            tu.tm_id.to_string(),
            tu.source_lang.as_str(),
            tu.target_lang.as_str(),
            tu.source,
            tu.target,
            tu.source_normalized,
            tu.source_hash as i64,
            tu.context_prev,
            tu.context_next,
            tu.context_prev_hash.map(|h| h as i64),
            tu.created_at.to_rfc3339(),
            tu.modified_at.to_rfc3339(),
            tu.last_used_at.map(|dt| dt.to_rfc3339()),
            tu.usage_count,
            tu.created_by,
            tu.origin,
            tu.quality,
            metadata_json,
            tu.voice_character_key,
            tu.voice_phase_key,
        ],
    )?;

    // Update TM entry count
    conn.execute(
        "UPDATE translation_memories SET entry_count = entry_count + 1, modified_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = ?",
        [tu.tm_id.to_string()],
    )?;

    Ok(())
}

/// Insert many units and bump their memories' entry counts, on the given
/// connection.
///
/// One prepared statement for the whole batch. It takes the caller's
/// connection so a service that owns a transaction gets the whole import on
/// that transaction: a failure anywhere leaves *no* units, rather than the
/// prefix a chunked loop would leave behind.
/// [`TmRepository::bulk_insert_tus`] is this wrapped in a transaction of its
/// own.
pub fn insert_tus(conn: &Connection, tus: &[TranslationUnit]) -> DbResult<usize> {
    if tus.is_empty() {
        return Ok(0);
    }

    let mut counts: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    {
        let mut stmt = conn.prepare(
            r#"
            INSERT INTO translation_units
            (id, tm_id, source_lang, target_lang, source, target, source_normalized, source_hash,
             context_prev, context_next, context_prev_hash, created_at, modified_at, last_used_at,
             usage_count, created_by, origin, quality, metadata,
             voice_character_key, voice_phase_key)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )?;

        for tu in tus {
            let metadata_json = serde_json::to_string(&tu.metadata).unwrap_or_default();
            stmt.execute(params![
                tu.id.to_string(),
                tu.tm_id.to_string(),
                tu.source_lang.as_str(),
                tu.target_lang.as_str(),
                tu.source,
                tu.target,
                tu.source_normalized,
                tu.source_hash as i64,
                tu.context_prev,
                tu.context_next,
                tu.context_prev_hash.map(|h| h as i64),
                tu.created_at.to_rfc3339(),
                tu.modified_at.to_rfc3339(),
                tu.last_used_at.map(|dt| dt.to_rfc3339()),
                tu.usage_count,
                tu.created_by,
                tu.origin,
                tu.quality,
                metadata_json,
                tu.voice_character_key,
                tu.voice_phase_key,
            ])?;
            *counts.entry(tu.tm_id.to_string()).or_insert(0) += 1;
        }
    }

    for (tm_id, added) in counts {
        conn.execute(
            "UPDATE translation_memories SET entry_count = entry_count + ?, modified_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = ?",
            params![added, tm_id],
        )?;
    }

    Ok(tus.len())
}

/// The unit the confirm operation `operation_id` created, in whichever memory
/// it was filed — identified by [`CONFIRM_OPERATION_ID_KEY`] in its metadata.
/// This is what lets a replayed confirm hand back the receipt it gave the
/// first time.
pub fn find_tu_created_by_confirm(
    conn: &Connection,
    operation_id: &Uuid,
) -> DbResult<Option<TranslationUnit>> {
    let result = conn
        .query_row(
            r#"
            SELECT * FROM translation_units
            WHERE json_valid(metadata)
              AND json_extract(metadata, ?) = ?
            ORDER BY created_at, id
            LIMIT 1
            "#,
            params![
                format!("$.properties.\"{CONFIRM_OPERATION_ID_KEY}\""),
                operation_id.to_string(),
            ],
            TmRepository::row_to_tu,
        )
        .optional()?;
    Ok(result)
}

/// The unit a confirm of `segment_id` at `revision` already wrote into
/// `tm_id`, if any — identified by the provenance properties
/// [`CONFIRM_SEGMENT_ID_KEY`] and [`CONFIRM_REVISION_KEY`] in its metadata.
///
/// Should more than one such unit ever exist the oldest is returned; the
/// idempotency rule in `confirm_to_tm_in_tx` means a second can only appear
/// through a write that bypassed it.
pub fn find_confirmed_tu(
    conn: &Connection,
    tm_id: &Uuid,
    segment_id: &Uuid,
    revision: i64,
) -> DbResult<Option<TranslationUnit>> {
    let result = conn
        .query_row(
            r#"
            SELECT * FROM translation_units
            WHERE tm_id = ?
              AND json_valid(metadata)
              AND json_extract(metadata, ?) = ?
              AND json_extract(metadata, ?) = ?
            ORDER BY created_at, id
            LIMIT 1
            "#,
            params![
                tm_id.to_string(),
                format!("$.properties.\"{CONFIRM_SEGMENT_ID_KEY}\""),
                segment_id.to_string(),
                format!("$.properties.\"{CONFIRM_REVISION_KEY}\""),
                revision.to_string(),
            ],
            TmRepository::row_to_tu,
        )
        .optional()?;
    Ok(result)
}

/// A unit in `tm_id` with exactly this source, target and voice scope, if
/// there is one. A confirm of a repeated line finds the unit the first
/// confirm wrote and does not add a second copy of the same pair.
pub fn find_tu_with_text(
    conn: &Connection,
    tm_id: &Uuid,
    source: &str,
    target: &str,
    character_key: Option<&str>,
    phase_key: Option<&str>,
) -> DbResult<Option<TranslationUnit>> {
    let result = conn
        .query_row(
            r#"
            SELECT * FROM translation_units
            WHERE tm_id = ?1 AND source = ?2 AND target = ?3
              AND voice_character_key IS ?4 AND voice_phase_key IS ?5
            ORDER BY created_at, id
            LIMIT 1
            "#,
            params![tm_id.to_string(), source, target, character_key, phase_key],
            TmRepository::row_to_tu,
        )
        .optional()?;
    Ok(result)
}

fn tm_type_to_str(tm_type: &TmType) -> &'static str {
    match tm_type {
        TmType::Master => "master",
        TmType::Project => "project",
        TmType::Reference => "reference",
    }
}

fn str_to_tm_type(s: &str) -> TmType {
    match s {
        "master" => TmType::Master,
        "project" => TmType::Project,
        "reference" => TmType::Reference,
        _ => TmType::Reference,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tm_crud() {
        let db = Database::in_memory().unwrap();
        let repo = TmRepository::new(&db);

        let tm = TranslationMemory::new_master(
            "Test TM".to_string(),
            LanguageCode::new_unchecked("en-US"),
            LanguageCode::new_unchecked("ja-JP"),
        );

        repo.create_tm(&tm).unwrap();
        
        let loaded = repo.get_tm(&tm.id).unwrap().unwrap();
        assert_eq!(loaded.name, "Test TM");
        assert_eq!(loaded.entry_count, 0);

        let tms = repo.list_tms().unwrap();
        assert_eq!(tms.len(), 1);
    }

    #[test]
    fn test_tu_crud() {
        let db = Database::in_memory().unwrap();
        let repo = TmRepository::new(&db);

        let tm = TranslationMemory::new_master(
            "Test TM".to_string(),
            LanguageCode::new_unchecked("en-US"),
            LanguageCode::new_unchecked("ja-JP"),
        );
        repo.create_tm(&tm).unwrap();

        let tu = TranslationUnit::new(
            tm.id,
            LanguageCode::new_unchecked("en-US"),
            LanguageCode::new_unchecked("ja-JP"),
            "Hello World".to_string(),
            "こんにちは世界".to_string(),
        );
        repo.add_tu(&tu).unwrap();

        let loaded = repo.get_tu(&tu.id).unwrap().unwrap();
        assert_eq!(loaded.source, "Hello World");

        // Check TM entry count updated
        let tm_loaded = repo.get_tm(&tm.id).unwrap().unwrap();
        assert_eq!(tm_loaded.entry_count, 1);
    }

    // =========================================================
    // Connection-scoped write path (L04-05)
    // =========================================================

    fn master_tm(db: &Database) -> TranslationMemory {
        let tm = TranslationMemory::new_master(
            "Test TM".to_string(),
            LanguageCode::new_unchecked("en-US"),
            LanguageCode::new_unchecked("ja-JP"),
        );
        TmRepository::new(db).create_tm(&tm).unwrap();
        tm
    }

    fn unit(tm_id: Uuid, source: &str, target: &str) -> TranslationUnit {
        TranslationUnit::new(
            tm_id,
            LanguageCode::new_unchecked("en-US"),
            LanguageCode::new_unchecked("ja-JP"),
            source.to_string(),
            target.to_string(),
        )
    }

    /// `insert_tu` on a transaction is the same write `add_tu` performs —
    /// including the entry-count bump — but stays inside the caller's
    /// transaction, so a rollback takes the unit and the count with it.
    #[test]
    fn insert_tu_writes_on_the_given_transaction_only() {
        let db = Database::in_memory().unwrap();
        let tm = master_tm(&db);
        let tu = unit(tm.id, "Hello World", "こんにちは世界");

        let mut conn = db.get().unwrap();
        let tx = conn.transaction().unwrap();
        insert_tu(&tx, &tu).unwrap();
        assert_eq!(
            tx.query_row(
                "SELECT entry_count FROM translation_memories WHERE id = ?",
                [tm.id.to_string()],
                |row| row.get::<_, i64>(0),
            )
            .unwrap(),
            1
        );
        tx.rollback().unwrap();

        let stored: i64 = conn
            .query_row("SELECT COUNT(*) FROM translation_units", [], |row| row.get(0))
            .unwrap();
        assert_eq!(stored, 0);
        assert_eq!(find_tm(&conn, &tm.id).unwrap().unwrap().entry_count, 0);

        // And committed, it reads back through the pooled repository exactly
        // as an `add_tu` unit would.
        let tx = conn.transaction().unwrap();
        insert_tu(&tx, &tu).unwrap();
        tx.commit().unwrap();
        drop(conn);
        let repo = TmRepository::new(&db);
        assert_eq!(repo.get_tu(&tu.id).unwrap().unwrap().source, "Hello World");
        assert_eq!(repo.get_tm(&tm.id).unwrap().unwrap().entry_count, 1);
    }

    #[test]
    fn find_confirmed_tu_matches_on_provenance_properties() {
        let db = Database::in_memory().unwrap();
        let tm = master_tm(&db);
        let other_tm = master_tm(&db);
        let segment_id = Uuid::new_v4();

        let mut confirmed = unit(tm.id, "Hello", "こんにちは");
        confirmed
            .metadata
            .properties
            .insert("confirm.segment_id".into(), segment_id.to_string());
        confirmed
            .metadata
            .properties
            .insert("confirm.revision".into(), "3".into());

        // Same words, no provenance: must not be mistaken for the confirm.
        let plain = unit(tm.id, "Hello", "こんにちは");

        // Same provenance, different memory.
        let mut elsewhere = unit(other_tm.id, "Hello", "こんにちは");
        elsewhere.metadata.properties = confirmed.metadata.properties.clone();

        let conn = db.get().unwrap();
        insert_tu(&conn, &confirmed).unwrap();
        insert_tu(&conn, &plain).unwrap();
        insert_tu(&conn, &elsewhere).unwrap();

        let found = find_confirmed_tu(&conn, &tm.id, &segment_id, 3)
            .unwrap()
            .expect("the provenanced unit");
        assert_eq!(found.id, confirmed.id);
        assert_eq!(found.metadata.properties["confirm.revision"], "3");

        assert!(find_confirmed_tu(&conn, &tm.id, &segment_id, 4).unwrap().is_none());
        assert!(find_confirmed_tu(&conn, &tm.id, &Uuid::new_v4(), 3).unwrap().is_none());
        assert_eq!(
            find_confirmed_tu(&conn, &other_tm.id, &segment_id, 3)
                .unwrap()
                .unwrap()
                .id,
            elsewhere.id
        );
    }

    #[test]
    fn is_tm_linked_reads_project_tm_links() {
        let db = Database::in_memory().unwrap();
        let tm = master_tm(&db);
        let project_id = crate::db::test_support::insert_test_project(&db);

        let conn = db.get().unwrap();
        assert!(!is_tm_linked(&conn, &project_id, &tm.id).unwrap());
        conn.execute(
            "INSERT INTO project_tm_links (project_id, tm_id) VALUES (?, ?)",
            params![project_id.to_string(), tm.id.to_string()],
        )
        .unwrap();
        assert!(is_tm_linked(&conn, &project_id, &tm.id).unwrap());
        assert!(!is_tm_linked(&conn, &Uuid::new_v4(), &tm.id).unwrap());
    }

    #[test]
    fn find_tm_link_distinguishes_unlinked_from_read_only() {
        let db = Database::in_memory().unwrap();
        let tm = master_tm(&db);
        let project_id = crate::db::test_support::insert_test_project(&db);

        let conn = db.get().unwrap();
        assert_eq!(find_tm_link(&conn, &project_id, &tm.id).unwrap(), None);
        conn.execute(
            "INSERT INTO project_tm_links (project_id, tm_id, priority, read_only) VALUES (?, ?, 7, 1)",
            params![project_id.to_string(), tm.id.to_string()],
        )
        .unwrap();
        assert_eq!(
            find_tm_link(&conn, &project_id, &tm.id).unwrap(),
            Some(TmLink { priority: 7, read_only: true })
        );
    }
}
