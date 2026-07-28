//! Translation Memory repository

use rusqlite::{params, OptionalExtension, Row};
use uuid::Uuid;

use crate::models::{
    LanguageCode, TmType, TranslationMemory, TranslationUnit, TuMetadata, VoiceScope,
};

use super::{Database, DbResult};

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
        let result = conn
            .query_row(
                "SELECT * FROM translation_memories WHERE id = ?",
                [id.to_string()],
                |row| Self::row_to_tm(row),
            )
            .optional()?;
        Ok(result)
    }

    /// List all TMs
    pub fn list_tms(&self) -> DbResult<Vec<TranslationMemory>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare("SELECT * FROM translation_memories ORDER BY name")?;
        let tms = stmt
            .query_map([], |row| Self::row_to_tm(row))?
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
            .query_map([tm_type_to_str(&tm_type)], |row| Self::row_to_tm(row))?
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
        let metadata_json = serde_json::to_string(&tu.metadata).unwrap_or_default();
        
        conn.execute(
            r#"
            INSERT INTO translation_units
            (id, tm_id, source_lang, target_lang, source, target, source_normalized, source_hash,
             context_prev, context_next, context_prev_hash, created_at, modified_at, last_used_at,
             usage_count, created_by, origin, quality, metadata, voice_character_key, voice_phase_key)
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
            "UPDATE translation_memories SET entry_count = entry_count + 1, modified_at = datetime('now') WHERE id = ?",
            [tu.tm_id.to_string()],
        )?;

        Ok(())
    }

    /// Get TU by ID
    pub fn get_tu(&self, id: &Uuid) -> DbResult<Option<TranslationUnit>> {
        let conn = self.db.get()?;
        let result = conn
            .query_row(
                "SELECT * FROM translation_units WHERE id = ?",
                [id.to_string()],
                |row| Self::row_to_tu(row),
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
            WHERE tm_id IN ({}) AND source_hash = ? AND source_lang = ? AND target_lang = ?
            ORDER BY usage_count DESC, modified_at DESC
            "#,
            placeholders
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
            .query_map(param_refs.as_slice(), |row| Self::row_to_tu(row))?
            .collect::<Result<Vec<_>, _>>()?;
        
        Ok(tus)
    }

    /// Find exact matches by hash **restricted to one voice scope**.
    ///
    /// A narrowing helper, not a matching rule: it returns only the TUs whose
    /// `(voice_character_key, voice_phase_key)` are exactly the pair given, with
    /// `None` meaning the column is NULL (hence `IS`, not `=`). Passing
    /// [`VoiceScope::none`] therefore selects the voice-neutral TUs only.
    ///
    /// Nothing here decides whether a TU is *usable* for a segment — that is
    /// [`VoiceScope::compare`]'s job alone, and the engine still calls
    /// [`Self::find_by_hash`] for ordinary lookups. This exists for the paths
    /// that genuinely want one scope and nothing else, such as few-shot example
    /// retrieval.
    pub fn find_by_hash_scoped(
        &self,
        tm_ids: &[Uuid],
        source_hash: u64,
        source_lang: &str,
        target_lang: &str,
        scope: &VoiceScope,
    ) -> DbResult<Vec<TranslationUnit>> {
        if tm_ids.is_empty() {
            return Ok(Vec::new());
        }

        let conn = self.db.get()?;
        let placeholders = tm_ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
        let sql = format!(
            r#"
            SELECT * FROM translation_units
            WHERE tm_id IN ({}) AND source_hash = ? AND source_lang = ? AND target_lang = ?
                  AND voice_character_key IS ? AND voice_phase_key IS ?
            ORDER BY usage_count DESC, modified_at DESC
            "#,
            placeholders
        );

        let mut stmt = conn.prepare(&sql)?;

        let mut params: Vec<Box<dyn rusqlite::ToSql>> = tm_ids
            .iter()
            .map(|id| Box::new(id.to_string()) as Box<dyn rusqlite::ToSql>)
            .collect();
        params.push(Box::new(source_hash as i64));
        params.push(Box::new(source_lang.to_string()));
        params.push(Box::new(target_lang.to_string()));
        params.push(Box::new(scope.character_key.clone()));
        params.push(Box::new(scope.phase_key.clone()));

        let param_refs: Vec<&dyn rusqlite::ToSql> = params.iter().map(|p| p.as_ref()).collect();

        let tus = stmt
            .query_map(param_refs.as_slice(), |row| Self::row_to_tu(row))?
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
            WHERE tm_id IN ({}) AND source_hash = ? AND context_prev_hash = ? 
                  AND source_lang = ? AND target_lang = ?
            ORDER BY usage_count DESC, modified_at DESC
            "#,
            placeholders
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
            .query_map(param_refs.as_slice(), |row| Self::row_to_tu(row))?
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
            WHERE tu.tm_id IN ({}) AND tu.source_lang = ? AND tu.target_lang = ?
                  AND tu_fts MATCH ?
            ORDER BY rank
            LIMIT ?
            "#,
            placeholders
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
            .query_map(param_refs.as_slice(), |row| Self::row_to_tu(row))?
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
            WHERE tm_id IN ({}) AND source_lang = ? AND target_lang = ?
            ORDER BY id
            LIMIT ? OFFSET ?
            "#,
            placeholders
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
            .query_map(param_refs.as_slice(), |row| Self::row_to_tu(row))?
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
                context_prev_hash = ?, modified_at = ?, last_used_at = ?, usage_count = ?, quality = ?, metadata = ?,
                voice_character_key = ?, voice_phase_key = ?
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
                tu.voice_character_key,
                tu.voice_phase_key,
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
            SET usage_count = usage_count + 1, last_used_at = datetime('now')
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
            "UPDATE translation_memories SET entry_count = entry_count - 1, modified_at = datetime('now') WHERE id = ?",
            [tm_id],
        )?;

        Ok(())
    }

    /// Bulk insert TUs (for import)
    pub fn bulk_insert_tus(&self, tus: &[TranslationUnit]) -> DbResult<usize> {
        if tus.is_empty() {
            return Ok(0);
        }

        let mut conn = self.db.get()?;
        let tx = conn.transaction()?;
        
        {
            let mut stmt = tx.prepare(
                r#"
                INSERT INTO translation_units
                (id, tm_id, source_lang, target_lang, source, target, source_normalized, source_hash,
                 context_prev, context_next, context_prev_hash, created_at, modified_at, last_used_at,
                 usage_count, created_by, origin, quality, metadata, voice_character_key, voice_phase_key)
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
            }
        }

        // Update TM entry counts
        let tm_id = tus[0].tm_id.to_string();
        tx.execute(
            "UPDATE translation_memories SET entry_count = entry_count + ?, modified_at = datetime('now') WHERE id = ?",
            params![tus.len() as i64, tm_id],
        )?;

        tx.commit()?;
        Ok(tus.len())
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
            created_at: crate::db::parse_db_timestamp(&row.get::<_, String>(6)?),
            modified_at: crate::db::parse_db_timestamp(&row.get::<_, String>(7)?),
            entry_count: row.get::<_, i64>(8)? as u32,
            client_id: row
                .get::<_, Option<String>>(9)?
                .and_then(|s| Uuid::parse_str(&s).ok()),
        })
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
            created_at: crate::db::parse_db_timestamp(&row.get::<_, String>(11)?),
            modified_at: crate::db::parse_db_timestamp(&row.get::<_, String>(12)?),
            last_used_at: row
                .get::<_, Option<String>>(13)?
                .map(|s| crate::db::parse_db_timestamp(&s)),
            usage_count: row.get::<_, i64>(14)? as u32,
            created_by: row.get(15)?,
            origin: row.get(16)?,
            quality: row.get::<_, Option<i64>>(17)?.map(|q| q as u8),
            metadata,
            // Named access, unlike the positional reads above: these two columns
            // are appended by migration 5, so their ordinal differs between a
            // fresh database and a migrated one only if further columns are ever
            // added. Every pre-v5 row reads back NULL/NULL, i.e. voice-neutral,
            // which is exactly today's behavior.
            voice_character_key: row.get("voice_character_key")?,
            voice_phase_key: row.get("voice_phase_key")?,
        })
    }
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

    fn test_tm(repo: &TmRepository) -> TranslationMemory {
        let tm = TranslationMemory::new_master(
            "Voice TM".to_string(),
            LanguageCode::new_unchecked("ja-JP"),
            LanguageCode::new_unchecked("en-US"),
        );
        repo.create_tm(&tm).unwrap();
        tm
    }

    fn scoped_tu(tm_id: Uuid, source: &str, scope: &VoiceScope) -> TranslationUnit {
        let mut tu = TranslationUnit::new(
            tm_id,
            LanguageCode::new_unchecked("ja-JP"),
            LanguageCode::new_unchecked("en-US"),
            source.to_string(),
            "I hate you".to_string(),
        );
        tu.voice_character_key = scope.character_key.clone();
        tu.voice_phase_key = scope.phase_key.clone();
        tu
    }

    /// Voice keys must survive both write paths, and a TU written without them
    /// must read back voice-neutral rather than as anything else.
    #[test]
    fn test_tu_round_trips_voice_keys() {
        let db = Database::in_memory().unwrap();
        let repo = TmRepository::new(&db);
        let tm = test_tm(&repo);

        let scoped = scoped_tu(tm.id, "きらい", &VoiceScope::new("miyako", "p3-yandere"));
        repo.add_tu(&scoped).unwrap();

        let loaded = repo.get_tu(&scoped.id).unwrap().unwrap();
        assert_eq!(loaded.voice_character_key.as_deref(), Some("miyako"));
        assert_eq!(loaded.voice_phase_key.as_deref(), Some("p3-yandere"));
        assert_eq!(loaded.voice_scope(), VoiceScope::new("miyako", "p3-yandere"));

        // Bulk import carries them too.
        let bulk = [
            scoped_tu(tm.id, "きらい2", &VoiceScope::character("miyako")),
            scoped_tu(tm.id, "きらい3", &VoiceScope::none()),
        ];
        repo.bulk_insert_tus(&bulk).unwrap();

        let character_only = repo.get_tu(&bulk[0].id).unwrap().unwrap();
        assert_eq!(character_only.voice_character_key.as_deref(), Some("miyako"));
        assert!(character_only.voice_phase_key.is_none());

        let neutral = repo.get_tu(&bulk[1].id).unwrap().unwrap();
        assert!(neutral.voice_scope().is_empty(), "legacy-shaped TU stays voice-neutral");

        // And an update can re-scope a TU.
        let mut rescoped = loaded.clone();
        rescoped.voice_phase_key = Some("p1-shy".to_string());
        repo.update_tu(&rescoped).unwrap();
        assert_eq!(
            repo.get_tu(&scoped.id).unwrap().unwrap().voice_phase_key.as_deref(),
            Some("p1-shy")
        );
    }

    /// The scoped lookup narrows by exact key pair, NULLs included, and leaves
    /// the unscoped lookup untouched.
    #[test]
    fn test_find_by_hash_scoped() {
        let db = Database::in_memory().unwrap();
        let repo = TmRepository::new(&db);
        let tm = test_tm(&repo);

        // The same source three times: phase 1, phase 3, and voice-neutral.
        let source = "きらい";
        let p1 = scoped_tu(tm.id, source, &VoiceScope::new("miyako", "p1-shy"));
        let p3 = scoped_tu(tm.id, source, &VoiceScope::new("miyako", "p3-yandere"));
        let neutral = scoped_tu(tm.id, source, &VoiceScope::none());
        repo.bulk_insert_tus(&[p1.clone(), p3.clone(), neutral.clone()]).unwrap();

        let tms = [tm.id];
        let hash = p1.source_hash;

        // Unscoped lookup still sees all three — matching behavior is unchanged.
        assert_eq!(repo.find_by_hash(&tms, hash, "ja-JP", "en-US").unwrap().len(), 3);

        let in_p3 = repo
            .find_by_hash_scoped(&tms, hash, "ja-JP", "en-US", &VoiceScope::new("miyako", "p3-yandere"))
            .unwrap();
        assert_eq!(in_p3.len(), 1);
        assert_eq!(in_p3[0].id, p3.id);

        // `IS ?` matches NULL, so the empty scope selects only the neutral TU.
        let unscoped_only = repo
            .find_by_hash_scoped(&tms, hash, "ja-JP", "en-US", &VoiceScope::none())
            .unwrap();
        assert_eq!(unscoped_only.len(), 1);
        assert_eq!(unscoped_only[0].id, neutral.id);

        // Character with no phase is its own scope, not a wildcard.
        assert!(repo
            .find_by_hash_scoped(&tms, hash, "ja-JP", "en-US", &VoiceScope::character("miyako"))
            .unwrap()
            .is_empty());

        // A character nobody stored anything for.
        assert!(repo
            .find_by_hash_scoped(&tms, hash, "ja-JP", "en-US", &VoiceScope::new("kaoru", "p1-shy"))
            .unwrap()
            .is_empty());
    }
}
