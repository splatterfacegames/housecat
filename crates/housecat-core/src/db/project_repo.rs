//! Project repository

use std::collections::HashMap;

use rusqlite::{params, OptionalExtension, Row};
use uuid::Uuid;

use crate::core::segmentation::word_count;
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
                |row| Self::row_to_project(row),
            )
            .optional()?;
        Ok(result)
    }

    /// Get a project with counters recalculated from its current segments.
    pub fn get_project_with_live_stats(&self, id: &Uuid) -> DbResult<Option<Project>> {
        let mut result = self.get_project(id)?;
        if let Some(project) = result.as_mut() {
            project.stats = self
                .read_live_project_stats(Some(id))?
                .remove(id)
                .unwrap_or_default();
        }
        Ok(result)
    }

    /// List all projects
    pub fn list_projects(&self) -> DbResult<Vec<Project>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare("SELECT * FROM projects ORDER BY modified_at DESC")?;
        let mut projects = stmt
            .query_map([], |row| Self::row_to_project(row))?
            .collect::<Result<Vec<_>, _>>()?;
        drop(stmt);
        drop(conn);
        let mut live_stats = self.read_live_project_stats(None)?;
        for project in &mut projects {
            project.stats = live_stats.remove(&project.id).unwrap_or_default();
        }
        Ok(projects)
    }

    /// Calculate current project summaries from segment content in one scan.
    /// The persisted JSON stats field is retained only for schema compatibility.
    fn read_live_project_stats(
        &self,
        project_id: Option<&Uuid>,
    ) -> DbResult<HashMap<Uuid, ProjectStats>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare(
            "SELECT project_id, source, target, status, locked FROM segments WHERE (?1 IS NULL OR project_id = ?1)",
        )?;
        let project_id_param = project_id.map(Uuid::to_string);
        let rows = stmt.query_map([project_id_param], |row| {
            let id_text: String = row.get(0)?;
            let id = Uuid::parse_str(&id_text).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })?;
            Ok((
                id,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, bool>(4)?,
            ))
        })?;

        let mut stats_by_project = HashMap::<Uuid, ProjectStats>::new();
        for row in rows {
            let (id, source, target, status, locked) = row?;
            let stats = stats_by_project.entry(id).or_default();
            let source_words = word_count(&source) as u32;

            stats.total_segments += 1;
            stats.total_words += source_words;
            stats.total_chars += source.chars().count() as u32;
            if !target.trim().is_empty() {
                stats.translated_segments += 1;
                stats.translated_words += source_words;
            }
            if status == "reviewed" || status == "approved" {
                stats.reviewed_segments += 1;
            }
            if status == "approved" {
                stats.approved_segments += 1;
            }
            if locked {
                stats.locked_segments += 1;
            }
        }
        for stats in stats_by_project.values_mut() {
            stats.recalculate_progress();
        }
        Ok(stats_by_project)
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
        let conn = self.db.get()?;
        conn.execute("DELETE FROM projects WHERE id = ?", [id.to_string()])?;
        Ok(())
    }

    // =========================================================
    // Project File CRUD
    // =========================================================

    /// Add file to project
    pub fn add_file(&self, file: &ProjectFile) -> DbResult<()> {
        let conn = self.db.get()?;
        let stats_json = serde_json::to_string(&file.stats).unwrap_or_default();
        
        conn.execute(
            r#"
            INSERT INTO project_files 
            (id, project_id, filename, format, relative_path, imported_at, modified_at, stats)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?)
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
                |row| Self::row_to_file(row),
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
            .query_map([project_id.to_string()], |row| Self::row_to_file(row))?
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
                    |row| Self::row_to_file(row),
                ) {
                    files.push(file);
                }
            } else {
                // Create a new project file entry
                let imported_at_dt = chrono::DateTime::parse_from_rfc3339(&imported_at)
                    .unwrap_or_else(|_| chrono::Utc::now().into())
                    .with_timezone(&chrono::Utc);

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
                |row| Self::row_to_client(row),
            )
            .optional()?;
        Ok(result)
    }

    /// List all clients
    pub fn list_clients(&self) -> DbResult<Vec<Client>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare("SELECT * FROM clients ORDER BY name")?;
        let clients = stmt
            .query_map([], |row| Self::row_to_client(row))?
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

    /// Get linked TM IDs for a project
    pub fn get_linked_tm_ids(&self, project_id: &Uuid) -> DbResult<Vec<Uuid>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare(
            "SELECT tm_id FROM project_tm_links WHERE project_id = ? ORDER BY priority",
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
            created_at: crate::db::parse_db_timestamp(&row.get::<_, String>(4)?),
            modified_at: crate::db::parse_db_timestamp(&row.get::<_, String>(5)?),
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

        Ok(ProjectFile {
            id: Uuid::parse_str(&row.get::<_, String>(0)?).unwrap(),
            project_id: Uuid::parse_str(&row.get::<_, String>(1)?).unwrap(),
            filename: row.get(2)?,
            format: str_to_format(&row.get::<_, String>(3)?),
            relative_path: std::path::PathBuf::from(row.get::<_, String>(4)?),
            imported_at: crate::db::parse_db_timestamp(&row.get::<_, String>(5)?),
            modified_at: crate::db::parse_db_timestamp(&row.get::<_, String>(6)?),
            stats,
        })
    }

    fn row_to_client(row: &Row) -> rusqlite::Result<Client> {
        Ok(Client {
            id: Uuid::parse_str(&row.get::<_, String>(0)?).unwrap(),
            name: row.get(1)?,
            email: row.get(2)?,
            notes: row.get(3)?,
            created_at: crate::db::parse_db_timestamp(&row.get::<_, String>(4)?),
            rate_per_word: row.get(5)?,
            currency: row.get(6)?,
        })
    }
}

fn format_to_str(format: &FileFormat) -> &'static str {
    match format {
        FileFormat::Xliff => "xliff",
        FileFormat::Xliff2 => "xliff2",
        FileFormat::SdlXliff => "sdlxliff",
        FileFormat::Tmx => "tmx",
        FileFormat::Tbx => "tbx",
        FileFormat::Docx => "docx",
        FileFormat::Xlsx => "xlsx",
        FileFormat::Pptx => "pptx",
        FileFormat::Html => "html",
        FileFormat::Xml => "xml",
        FileFormat::Json => "json",
        FileFormat::Yaml => "yaml",
        FileFormat::Po => "po",
        FileFormat::Properties => "properties",
        FileFormat::Resx => "resx",
        FileFormat::Srt => "srt",
        FileFormat::Vtt => "vtt",
        FileFormat::Txt => "txt",
        FileFormat::Csv => "csv",
        FileFormat::Markdown => "markdown",
        FileFormat::Idml => "idml",
        FileFormat::Mif => "mif",
        FileFormat::AndroidXml => "android_xml",
        FileFormat::Unknown => "unknown",
    }
}

fn str_to_format(s: &str) -> FileFormat {
    match s {
        "xliff" => FileFormat::Xliff,
        "xliff2" => FileFormat::Xliff2,
        "sdlxliff" => FileFormat::SdlXliff,
        "tmx" => FileFormat::Tmx,
        "tbx" => FileFormat::Tbx,
        "docx" => FileFormat::Docx,
        "xlsx" => FileFormat::Xlsx,
        "pptx" => FileFormat::Pptx,
        "html" => FileFormat::Html,
        "xml" => FileFormat::Xml,
        "json" => FileFormat::Json,
        "yaml" => FileFormat::Yaml,
        "po" => FileFormat::Po,
        "properties" => FileFormat::Properties,
        "resx" => FileFormat::Resx,
        "srt" => FileFormat::Srt,
        "vtt" => FileFormat::Vtt,
        "txt" => FileFormat::Txt,
        "csv" => FileFormat::Csv,
        "markdown" => FileFormat::Markdown,
        "idml" => FileFormat::Idml,
        "mif" => FileFormat::Mif,
        "android_xml" | "androidxml" => FileFormat::AndroidXml,
        _ => FileFormat::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_support::insert_test_file;
    use crate::db::SegmentRepository;
    use crate::models::{Segment, SegmentStatus};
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
    fn project_reads_recalculate_stats_from_segments_after_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("housecat.db");
        let project_id;

        {
            let db = Database::new(db_path.clone()).unwrap();
            let project = Project::new(
                "Live Stats".to_string(),
                LanguageCode::new_unchecked("en-US"),
                LanguageCode::new_unchecked("fr-FR"),
                dir.path().join("project"),
            );
            project_id = project.id;
            ProjectRepository::new(&db).create_project(&project).unwrap();

            let file_id = insert_test_file(&db, &project_id);
            let mut reviewed = Segment::new(
                file_id,
                project_id,
                0,
                "Hello world".to_string(),
            );
            reviewed.target = "Bonjour le monde".to_string();
            reviewed.status = SegmentStatus::Reviewed;

            let mut approved = Segment::new(
                file_id,
                project_id,
                1,
                "こんにちは".to_string(),
            );
            approved.target = "   ".to_string();
            approved.status = SegmentStatus::Approved;
            approved.locked = true;

            SegmentRepository::new(&db)
                .bulk_insert_segments(&[reviewed, approved])
                .unwrap();
        }

        let reopened = Database::new(db_path).unwrap();
        let repo = ProjectRepository::new(&reopened);
        let project = repo
            .get_project_with_live_stats(&project_id)
            .unwrap()
            .unwrap();
        assert_live_stats(&project.stats);

        let listed = repo.list_projects().unwrap();
        let listed_project = listed.iter().find(|project| project.id == project_id).unwrap();
        assert_live_stats(&listed_project.stats);
    }

    fn assert_live_stats(stats: &ProjectStats) {
        assert_eq!(stats.total_segments, 2);
        assert_eq!(stats.translated_segments, 1);
        assert_eq!(stats.reviewed_segments, 2);
        assert_eq!(stats.approved_segments, 1);
        assert_eq!(stats.locked_segments, 1);
        assert_eq!(stats.total_words, 7);
        assert_eq!(stats.translated_words, 2);
        assert_eq!(stats.total_chars, 16);
        assert_eq!(stats.progress, 50.0);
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
}
