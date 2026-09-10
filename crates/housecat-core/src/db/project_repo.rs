//! Project repository

use rusqlite::{params, Connection, OptionalExtension, Row};
use uuid::Uuid;

use crate::models::{
    Client, FileFormat, FileStats, LanguageCode, Project, ProjectFile, ProjectSettings, ProjectStats,
};

use super::{Database, DbResult};

/// Project Repository
pub struct ProjectRepository<'a> {
    db: &'a Database,
}

impl<'a> ProjectRepository<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    // =========================================================
    // Project CRUD
    // =========================================================

    /// Create a new project
    pub fn create_project(&self, project: &Project) -> DbResult<()> {
        let conn = self.db.get()?;
        let settings_json = serde_json::to_string(&project.settings).unwrap_or_default();
        let stats_json = serde_json::to_string(&project.stats).unwrap_or_default();
        
        conn.execute(
            r#"
            INSERT INTO projects 
            (id, name, source_lang, target_lang, created_at, modified_at, path, settings, stats, client_id)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
            params![
                project.id.to_string(),
                project.name,
                project.source_lang.as_str(),
                project.target_lang.as_str(),
                project.created_at.to_rfc3339(),
                project.modified_at.to_rfc3339(),
                project.path.to_string_lossy().to_string(),
                settings_json,
                stats_json,
                None::<String>, // client_id
            ],
        )?;
        Ok(())
    }

    /// Get project by ID
    pub fn get_project(&self, id: &Uuid) -> DbResult<Option<Project>> {
        let conn = self.db.get()?;
        let result = conn
            .query_row(
                "SELECT * FROM projects WHERE id = ?",
                [id.to_string()],
                Self::row_to_project,
            )
            .optional()?;
        match result {
            Some(mut project) => {
                project.stats = Self::compute_stats(&conn, &project.id)?;
                Ok(Some(project))
            }
            None => Ok(None),
        }
    }

    /// Get a project with its counters recalculated from current segments.
    ///
    /// `get_project` returns the stats column as stored, which is a snapshot
    /// taken at import time and stale the moment a segment is translated.
    pub fn get_project_with_live_stats(&self, id: &Uuid) -> DbResult<Option<Project>> {
        let mut result = self.get_project(id)?;
        if let Some(project) = result.as_mut() {
            let conn = self.db.get()?;
            project.stats = Self::compute_stats(&conn, id)?;
        }
        Ok(result)
    }

    /// List all projects
    pub fn list_projects(&self) -> DbResult<Vec<Project>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare("SELECT * FROM projects ORDER BY modified_at DESC")?;
        let mut projects = stmt
            .query_map([], Self::row_to_project)?
            .collect::<Result<Vec<_>, _>>()?;
        for project in &mut projects {
            project.stats = Self::compute_stats(&conn, &project.id)?;
        }
        Ok(projects)
    }

    /// Derive project statistics from the segments currently stored for it.
    ///
    /// The `projects.stats` column is only a snapshot taken at import time, so counters
    /// there go stale as soon as a segment is translated.
    fn compute_stats(conn: &Connection, project_id: &Uuid) -> DbResult<ProjectStats> {
        let mut stmt = conn.prepare(
            "SELECT status, locked, source, target FROM segments WHERE project_id = ?",
        )?;
        let rows = stmt.query_map([project_id.to_string()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
            ))
        })?;

        let mut stats = ProjectStats::default();
        for row in rows {
            let (status, locked, source, target) = row?;
            stats.total_segments += 1;
            stats.total_words += source.split_whitespace().count() as u32;
            stats.total_chars += source.chars().count() as u32;
            if locked != 0 {
                stats.locked_segments += 1;
            }
            match status.as_str() {
                "reviewed" => stats.reviewed_segments += 1,
                "approved" => stats.approved_segments += 1,
                _ => {}
            }
            let is_translated = target.as_deref().is_some_and(|t| !t.trim().is_empty());
            if is_translated {
                stats.translated_segments += 1;
                stats.translated_words += source.split_whitespace().count() as u32;
            }
        }
        stats.recalculate_progress();
        Ok(stats)
    }

    /// Update project
    pub fn update_project(&self, project: &Project) -> DbResult<()> {
        let conn = self.db.get()?;
        let settings_json = serde_json::to_string(&project.settings).unwrap_or_default();
        let stats_json = serde_json::to_string(&project.stats).unwrap_or_default();
        
        conn.execute(
            r#"
            UPDATE projects 
            SET name = ?, modified_at = ?, settings = ?, stats = ?
            WHERE id = ?
            "#,
            params![
                project.name,
                project.modified_at.to_rfc3339(),
                settings_json,
                stats_json,
                project.id.to_string(),
            ],
        )?;
        Ok(())
    }

    /// Delete project
    pub fn delete_project(&self, id: &Uuid) -> DbResult<()> {
        let mut conn = self.db.get()?;
        // IMMEDIATE: the shared-card transfers below append to the asset
        // catalog, which is only mutated under its lease inside an
        // IMMEDIATE transaction (archive contract, rule 1).
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        // Move shared cards' canonical owner before the project's cascading
        // delete, so cards linked to another project remain usable there.
        // Each move is a `transfer` event in the new owner's chain (archive
        // contract: "transfer ... is recorded by the deleting service before
        // DELETE FROM projects"); the new owner is the lowest linked project
        // id, so the choice is deterministic.
        let shared: Vec<(Uuid, Uuid)> = {
            let mut statement = tx.prepare(
                "SELECT c.id, (
                   SELECT pcc.project_id FROM project_character_cards pcc
                   WHERE pcc.character_card_id = c.id AND pcc.project_id <> ?1
                   ORDER BY pcc.project_id LIMIT 1
                 ) AS new_owner
                 FROM character_cards c
                 WHERE c.project_id = ?1 AND new_owner IS NOT NULL
                 ORDER BY c.id",
            )?;
            let rows = statement
                .query_map([id.to_string()], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            rows.into_iter()
                .map(|(card, owner)| Ok((super::parse_db_uuid(&card)?, super::parse_db_uuid(&owner)?)))
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        let store = super::archive_store::AssetStore::for_database(self.db);
        for (card, new_owner) in shared {
            crate::services::assets::transfer_card_in_tx(&tx, &store, card, new_owner)
                .map_err(|e| super::DbError::Validation(e.to_string()))?;
        }
        // Terminal operations are not children of projects, while their
        // dispatch rows are. The operation and change rows are retained
        // (archive contract, root decision M1); what keeps them admissible
        // once the dispatch row cascades is a provenance decision recorded
        // here, before DELETE FROM projects, for every terminal operation
        // the project's dispatches reference.
        crate::services::assets::record_project_deletion_provenance_in_tx(&tx, *id)
            .map_err(|e| super::DbError::Validation(e.to_string()))?;
        tx.execute("DELETE FROM projects WHERE id = ?", [id.to_string()])?;
        tx.commit()?;
        Ok(())
    }

    // =========================================================
    // Project File CRUD
    // =========================================================

    /// Add file to project
    pub fn add_file(&self, file: &ProjectFile) -> DbResult<()> {
        let conn = self.db.get()?;
        let stats_json = serde_json::to_string(&file.stats).unwrap_or_default();
        let metadata_json = serde_json::to_string(&file.metadata).unwrap_or_default();
        
        conn.execute(
            r#"
            INSERT INTO project_files 
            (id, project_id, filename, format, relative_path, imported_at, modified_at, stats, metadata)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
            params![
                file.id.to_string(),
                file.project_id.to_string(),
                file.filename,
                format_to_str(&file.format),
                file.relative_path.to_string_lossy().to_string(),
                file.imported_at.to_rfc3339(),
                file.modified_at.to_rfc3339(),
                stats_json,
                metadata_json,
            ],
        )?;
        Ok(())
    }

    /// Get file by ID
    pub fn get_file(&self, id: &Uuid) -> DbResult<Option<ProjectFile>> {
        let conn = self.db.get()?;
        let result = conn
            .query_row(
                "SELECT * FROM project_files WHERE id = ?",
                [id.to_string()],
                Self::row_to_file,
            )
            .optional()?;
        Ok(result)
    }

    /// List files in a project
    pub fn list_files(&self, project_id: &Uuid) -> DbResult<Vec<ProjectFile>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare(
            "SELECT * FROM project_files WHERE project_id = ? ORDER BY filename",
        )?;
        let files = stmt
            .query_map([project_id.to_string()], Self::row_to_file)?
            .collect::<Result<Vec<_>, _>>()?;

        // If no files found, try to reconstruct from segments
        if files.is_empty() {
            drop(stmt);
            return self.reconstruct_files_from_segments(project_id);
        }

        Ok(files)
    }

    /// Reconstruct project files from segments (for legacy projects)
    fn reconstruct_files_from_segments(&self, project_id: &Uuid) -> DbResult<Vec<ProjectFile>> {
        let conn = self.db.get()?;

        // Get distinct file_ids from segments for this project
        let mut stmt = conn.prepare(
            r#"
            SELECT DISTINCT file_id,
                   COUNT(*) as total_segments,
                   SUM(CASE WHEN target != '' THEN 1 ELSE 0 END) as translated_segments,
                   MIN(created_at) as imported_at
            FROM segments
            WHERE project_id = ?
            GROUP BY file_id
            "#
        )?;

        let file_infos: Vec<(String, u32, u32, String)> = stmt
            .query_map([project_id.to_string()], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, u32>(1)?,
                    row.get::<_, u32>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let mut files = Vec::new();

        for (file_id, total_segments, translated_segments, imported_at) in file_infos {
            let file_uuid = match Uuid::parse_str(&file_id) {
                Ok(u) => u,
                Err(_) => continue,
            };

            // Check if file already exists in project_files
            let exists: bool = conn.query_row(
                "SELECT 1 FROM project_files WHERE id = ?",
                [&file_id],
                |_| Ok(true),
            ).unwrap_or(false);

            if exists {
                // File exists, fetch and return it
                if let Ok(file) = conn.query_row(
                    "SELECT * FROM project_files WHERE id = ?",
                    [&file_id],
                    Self::row_to_file,
                ) {
                    files.push(file);
                }
            } else {
                // Create a new project file entry
                let imported_at_dt = crate::db::parse_datetime(&imported_at);

                let file = ProjectFile {
                    id: file_uuid,
                    project_id: *project_id,
                    filename: format!("imported_file_{}.xliff", &file_id[..8]),
                    format: FileFormat::Xliff,
                    relative_path: std::path::PathBuf::from(format!("imported_file_{}.xliff", &file_id[..8])),
                    imported_at: imported_at_dt,
                    modified_at: chrono::Utc::now(),
                    stats: FileStats {
                        total_segments,
                        translated_segments,
                        total_words: 0,
                        translated_words: 0,
                    },
                    metadata: std::collections::HashMap::new(),
                };

                // Save to database
                if self.add_file(&file).is_ok() {
                    files.push(file);
                }
            }
        }

        Ok(files)
    }

    /// Update file
    pub fn update_file(&self, file: &ProjectFile) -> DbResult<()> {
        let conn = self.db.get()?;
        let stats_json = serde_json::to_string(&file.stats).unwrap_or_default();
        
        conn.execute(
            r#"
            UPDATE project_files 
            SET modified_at = ?, stats = ?
            WHERE id = ?
            "#,
            params![
                file.modified_at.to_rfc3339(),
                stats_json,
                file.id.to_string(),
            ],
        )?;
        Ok(())
    }

    /// Replace parser metadata captured during import/reimport.
    pub fn update_file_metadata(
        &self,
        id: &Uuid,
        metadata: &std::collections::HashMap<String, String>,
    ) -> DbResult<()> {
        let conn = self.db.get()?;
        let metadata_json = serde_json::to_string(metadata).unwrap_or_default();
        conn.execute(
            "UPDATE project_files SET metadata = ?, modified_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = ?",
            params![metadata_json, id.to_string()],
        )?;
        Ok(())
    }

    /// Delete file
    pub fn delete_file(&self, id: &Uuid) -> DbResult<()> {
        let conn = self.db.get()?;
        conn.execute("DELETE FROM project_files WHERE id = ?", [id.to_string()])?;
        Ok(())
    }

    // =========================================================
    // Client CRUD
    // =========================================================

    /// Create a client
    pub fn create_client(&self, client: &Client) -> DbResult<()> {
        let conn = self.db.get()?;
        conn.execute(
            r#"
            INSERT INTO clients (id, name, email, notes, created_at, rate_per_word, currency)
            VALUES (?, ?, ?, ?, ?, ?, ?)
            "#,
            params![
                client.id.to_string(),
                client.name,
                client.email,
                client.notes,
                client.created_at.to_rfc3339(),
                client.rate_per_word,
                client.currency,
            ],
        )?;
        Ok(())
    }

    /// Get client by ID
    pub fn get_client(&self, id: &Uuid) -> DbResult<Option<Client>> {
        let conn = self.db.get()?;
        let result = conn
            .query_row(
                "SELECT * FROM clients WHERE id = ?",
                [id.to_string()],
                Self::row_to_client,
            )
            .optional()?;
        Ok(result)
    }

    /// List all clients
    pub fn list_clients(&self) -> DbResult<Vec<Client>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare("SELECT * FROM clients ORDER BY name")?;
        let clients = stmt
            .query_map([], Self::row_to_client)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(clients)
    }

    /// Update client
    pub fn update_client(&self, client: &Client) -> DbResult<()> {
        let conn = self.db.get()?;
        conn.execute(
            r#"
            UPDATE clients 
            SET name = ?, email = ?, notes = ?, rate_per_word = ?, currency = ?
            WHERE id = ?
            "#,
            params![
                client.name,
                client.email,
                client.notes,
                client.rate_per_word,
                client.currency,
                client.id.to_string(),
            ],
        )?;
        Ok(())
    }

    /// Delete client
    pub fn delete_client(&self, id: &Uuid) -> DbResult<()> {
        let conn = self.db.get()?;
        conn.execute("DELETE FROM clients WHERE id = ?", [id.to_string()])?;
        Ok(())
    }

    // =========================================================
    // Project-TM Links
    // =========================================================

    /// Link TM to project
    pub fn link_tm(&self, project_id: &Uuid, tm_id: &Uuid, priority: i32, read_only: bool) -> DbResult<()> {
        let conn = self.db.get()?;
        conn.execute(
            r#"
            INSERT OR REPLACE INTO project_tm_links (project_id, tm_id, priority, read_only)
            VALUES (?, ?, ?, ?)
            "#,
            params![
                project_id.to_string(),
                tm_id.to_string(),
                priority,
                read_only,
            ],
        )?;
        Ok(())
    }

    /// Unlink TM from project
    pub fn unlink_tm(&self, project_id: &Uuid, tm_id: &Uuid) -> DbResult<()> {
        let conn = self.db.get()?;
        conn.execute(
            "DELETE FROM project_tm_links WHERE project_id = ? AND tm_id = ?",
            params![project_id.to_string(), tm_id.to_string()],
        )?;
        Ok(())
    }

    /// Get linked TM IDs for a project, in priority order.
    ///
    /// This used to be its own `SELECT tm_id … ORDER BY priority`, which
    /// discarded `read_only` entirely and — because it did not tie-break —
    /// returned two links at the same priority in whatever order SQLite felt
    /// like. Its query is **replaced** by a projection of
    /// [`crate::db::tm_repo::list_project_tm_links`], which is now the one
    /// definition of what a project's memories are and in what order: the
    /// list here and the flag-carrying list a confirm resolves its
    /// destination from cannot disagree, because they are the same read.
    ///
    /// Callers that need the flags want [`Self::get_project_tm_links`], or
    /// `services::project_resources::project_tm_ids` for the ids on a
    /// connection they already hold.
    pub fn get_linked_tm_ids(&self, project_id: &Uuid) -> DbResult<Vec<Uuid>> {
        let conn = self.db.get()?;
        Ok(crate::db::tm_repo::list_project_tm_links(&conn, project_id)?
            .into_iter()
            .map(|link| link.tm_id)
            .collect())
    }

    /// Every TM linked to a project, in priority order, **with** the
    /// `read_only` flag and the memory's type.
    ///
    /// [`Self::get_linked_tm_ids`] projects the same rows down to ids, which
    /// is right for "which memories do we search" and useless for "which
    /// memory may a confirm teach": it discards the one column that answers
    /// that. Rather than change `get_linked_tm_ids` — every caller of it
    /// genuinely wants only the search list, and widening its return type
    /// would churn them for nothing — this is an adjacent read that keeps the
    /// columns. `services::confirm` decides eligibility from it.
    pub fn get_project_tm_links(
        &self,
        project_id: &Uuid,
    ) -> DbResult<Vec<crate::db::tm_repo::ProjectTmLink>> {
        let conn = self.db.get()?;
        crate::db::tm_repo::list_project_tm_links(&conn, project_id)
    }

    // =========================================================
    // Project-Glossary Links
    // =========================================================

    /// Link glossary to project
    pub fn link_glossary(&self, project_id: &Uuid, glossary_id: &Uuid, priority: i32) -> DbResult<()> {
        let conn = self.db.get()?;
        conn.execute(
            r#"
            INSERT OR REPLACE INTO project_glossary_links (project_id, glossary_id, priority)
            VALUES (?, ?, ?)
            "#,
            params![
                project_id.to_string(),
                glossary_id.to_string(),
                priority,
            ],
        )?;
        Ok(())
    }

    /// Unlink glossary from project
    pub fn unlink_glossary(&self, project_id: &Uuid, glossary_id: &Uuid) -> DbResult<()> {
        let conn = self.db.get()?;
        conn.execute(
            "DELETE FROM project_glossary_links WHERE project_id = ? AND glossary_id = ?",
            params![project_id.to_string(), glossary_id.to_string()],
        )?;
        Ok(())
    }

    /// Get linked glossary IDs for a project
    pub fn get_linked_glossary_ids(&self, project_id: &Uuid) -> DbResult<Vec<Uuid>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare(
            "SELECT glossary_id FROM project_glossary_links WHERE project_id = ? ORDER BY priority",
        )?;
        let ids = stmt
            .query_map([project_id.to_string()], |row| {
                let id_str: String = row.get(0)?;
                Ok(Uuid::parse_str(&id_str).unwrap())
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(ids)
    }

    // =========================================================
    // Helper functions
    // =========================================================

    fn row_to_project(row: &Row) -> rusqlite::Result<Project> {
        let settings: ProjectSettings = row
            .get::<_, Option<String>>(7)?
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        
        let stats: ProjectStats = row
            .get::<_, Option<String>>(8)?
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        Ok(Project {
            id: Uuid::parse_str(&row.get::<_, String>(0)?).unwrap(),
            name: row.get(1)?,
            source_lang: LanguageCode::new_unchecked(&row.get::<_, String>(2)?),
            target_lang: LanguageCode::new_unchecked(&row.get::<_, String>(3)?),
            created_at: crate::db::parse_datetime(&row.get::<_, String>(4)?),
            modified_at: crate::db::parse_datetime(&row.get::<_, String>(5)?),
            path: std::path::PathBuf::from(row.get::<_, String>(6)?),
            settings,
            stats,
        })
    }

    fn row_to_file(row: &Row) -> rusqlite::Result<ProjectFile> {
        let stats: FileStats = row
            .get::<_, Option<String>>(7)?
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let metadata: std::collections::HashMap<String, String> = row
            .get::<_, Option<String>>(8)
            .ok()
            .flatten()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        Ok(ProjectFile {
            id: Uuid::parse_str(&row.get::<_, String>(0)?).unwrap(),
            project_id: Uuid::parse_str(&row.get::<_, String>(1)?).unwrap(),
            filename: row.get(2)?,
            format: str_to_format(&row.get::<_, String>(3)?),
            relative_path: std::path::PathBuf::from(row.get::<_, String>(4)?),
            imported_at: crate::db::parse_datetime(&row.get::<_, String>(5)?),
            modified_at: crate::db::parse_datetime(&row.get::<_, String>(6)?),
            stats,
            metadata,
        })
    }

    fn row_to_client(row: &Row) -> rusqlite::Result<Client> {
        Ok(Client {
            id: Uuid::parse_str(&row.get::<_, String>(0)?).unwrap(),
            name: row.get(1)?,
            email: row.get(2)?,
            notes: row.get(3)?,
            created_at: crate::db::parse_datetime(&row.get::<_, String>(4)?),
            rate_per_word: row.get(5)?,
            currency: row.get(6)?,
        })
    }
}

fn format_to_str(format: &FileFormat) -> &'static str {
    format.as_str()
}

fn str_to_format(s: &str) -> FileFormat {
    FileFormat::from_id(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_project_crud() {
        let db = Database::in_memory().unwrap();
        let repo = ProjectRepository::new(&db);

        let project = Project::new(
            "Test Project".to_string(),
            LanguageCode::new_unchecked("en-US"),
            LanguageCode::new_unchecked("ja-JP"),
            PathBuf::from("/test/path"),
        );

        repo.create_project(&project).unwrap();
        
        let loaded = repo.get_project(&project.id).unwrap().unwrap();
        assert_eq!(loaded.name, "Test Project");
    }

    #[test]
    fn test_client_crud() {
        let db = Database::in_memory().unwrap();
        let repo = ProjectRepository::new(&db);

        let client = Client::new("Test Client".to_string());
        repo.create_client(&client).unwrap();
        
        let loaded = repo.get_client(&client.id).unwrap().unwrap();
        assert_eq!(loaded.name, "Test Client");
    }

    #[test]
    fn project_file_round_trip_preserves_parser_metadata() {
        let db = Database::in_memory().unwrap();
        let repo = ProjectRepository::new(&db);
        let project = Project::new(
            "Parser metadata".into(),
            LanguageCode::new_unchecked("en"),
            LanguageCode::new_unchecked("ja"),
            PathBuf::from("/tmp/parser-metadata"),
        );
        repo.create_project(&project).unwrap();
        let mut metadata = std::collections::HashMap::new();
        metadata.insert("source_template".into(), "# heading\n".into());
        metadata.insert("target_language".into(), "ja".into());
        let file = ProjectFile {
            id: Uuid::new_v4(),
            project_id: project.id,
            filename: "strings.md".into(),
            format: FileFormat::Markdown,
            relative_path: PathBuf::from("strings.md"),
            imported_at: chrono::Utc::now(),
            modified_at: chrono::Utc::now(),
            stats: FileStats::default(),
            metadata: metadata.clone(),
        };
        repo.add_file(&file).unwrap();
        assert_eq!(repo.get_file(&file.id).unwrap().unwrap().metadata, metadata);
    }

    #[test]
    fn deleting_project_preserves_shared_cards_but_removes_private_cards() {
        let db = Database::in_memory().unwrap();
        let repo = ProjectRepository::new(&db);
        let p1 = Project::new("One".into(), LanguageCode::new_unchecked("en"), LanguageCode::new_unchecked("ja"), PathBuf::from("/one"));
        let p2 = Project::new("Two".into(), LanguageCode::new_unchecked("en"), LanguageCode::new_unchecked("ja"), PathBuf::from("/two"));
        repo.create_project(&p1).unwrap();
        repo.create_project(&p2).unwrap();
        let shared = Uuid::new_v4();
        let private = Uuid::new_v4();
        let conn = db.get().unwrap();
        for (id, project) in [(shared, p1.id), (private, p1.id)] {
            conn.execute("INSERT INTO character_cards (id,project_id,name,data) VALUES (?,?,?,?)", rusqlite::params![id.to_string(), project.to_string(), "Card", "{}"] ).unwrap();
        }
        conn.execute("INSERT INTO project_character_cards VALUES (?,?)", rusqlite::params![p1.id.to_string(), shared.to_string()]).unwrap();
        conn.execute("INSERT INTO project_character_cards VALUES (?,?)", rusqlite::params![p2.id.to_string(), shared.to_string()]).unwrap();
        conn.execute("INSERT INTO project_character_cards VALUES (?,?)", rusqlite::params![p1.id.to_string(), private.to_string()]).unwrap();
        drop(conn);

        repo.delete_project(&p1.id).unwrap();
        let conn = db.get().unwrap();
        assert_eq!(conn.query_row("SELECT project_id FROM character_cards WHERE id=?", [shared.to_string()], |r| r.get::<_, String>(0)).unwrap(), p2.id.to_string());
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM project_character_cards WHERE project_id=? AND character_card_id=?", rusqlite::params![p2.id.to_string(), shared.to_string()], |r| r.get::<_, i32>(0)).unwrap(), 1);
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM character_cards WHERE id=?", [private.to_string()], |r| r.get::<_, i32>(0)).unwrap(), 0);
    }
}
