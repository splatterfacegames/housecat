//! Translation Prompt repository

use rusqlite::{params, OptionalExtension, Row};
use uuid::Uuid;

use crate::models::TranslationPrompt;

use super::{Database, DbResult};

/// Prompt Repository for database operations
pub struct PromptRepository<'a> {
    db: &'a Database,
}

impl<'a> PromptRepository<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    // =========================================================
    // Translation Prompt CRUD
    // =========================================================

    /// Create a new translation prompt
    pub fn create_prompt(
        &self,
        name: String,
        model_target: Option<String>,
        system_prompt: String,
        user_template: String,
        character_card_ids: Vec<Uuid>,
    ) -> DbResult<TranslationPrompt> {
        let prompt = TranslationPrompt::new(
            name,
            model_target,
            system_prompt,
            user_template,
            character_card_ids,
        );

        let conn = self.db.get()?;
        let character_ids_json = serde_json::to_string(&prompt.character_card_ids)
            .unwrap_or_else(|_| "[]".to_string());

        conn.execute(
            r#"
            INSERT INTO translation_prompts
            (id, name, version, model_target, system_prompt, user_template,
             character_card_ids, parent_id, is_deleted, created_at, updated_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
            params![
                prompt.id.to_string(),
                prompt.name,
                prompt.version as i64,
                prompt.model_target,
                prompt.system_prompt,
                prompt.user_template,
                character_ids_json,
                prompt.parent_id.map(|id| id.to_string()),
                prompt.is_deleted as i64,
                prompt.created_at.to_rfc3339(),
                prompt.updated_at.to_rfc3339(),
            ],
        )?;

        Ok(prompt)
    }

    /// Update a prompt - creates a new version, returns the new prompt
    pub fn update_prompt(
        &self,
        id: &Uuid,
        model_target: Option<String>,
        system_prompt: String,
        user_template: String,
        character_card_ids: Vec<Uuid>,
    ) -> DbResult<TranslationPrompt> {
        // Get the existing prompt
        let existing = self.get_prompt(id)?
            .ok_or_else(|| super::DbError::NotInitialized)?;

        // Create a new version
        let new_prompt = existing.create_new_version(
            model_target,
            system_prompt,
            user_template,
            character_card_ids,
        );

        let conn = self.db.get()?;
        let character_ids_json = serde_json::to_string(&new_prompt.character_card_ids)
            .unwrap_or_else(|_| "[]".to_string());

        conn.execute(
            r#"
            INSERT INTO translation_prompts
            (id, name, version, model_target, system_prompt, user_template,
             character_card_ids, parent_id, is_deleted, created_at, updated_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
            params![
                new_prompt.id.to_string(),
                new_prompt.name,
                new_prompt.version as i64,
                new_prompt.model_target,
                new_prompt.system_prompt,
                new_prompt.user_template,
                character_ids_json,
                new_prompt.parent_id.map(|id| id.to_string()),
                new_prompt.is_deleted as i64,
                new_prompt.created_at.to_rfc3339(),
                new_prompt.updated_at.to_rfc3339(),
            ],
        )?;

        Ok(new_prompt)
    }

    /// Get a prompt by ID
    pub fn get_prompt(&self, id: &Uuid) -> DbResult<Option<TranslationPrompt>> {
        let conn = self.db.get()?;
        let result = conn
            .query_row(
                "SELECT * FROM translation_prompts WHERE id = ? AND is_deleted = 0",
                [id.to_string()],
                |row| Self::row_to_prompt(row),
            )
            .optional()?;
        Ok(result)
    }

    /// Get all versions of a named prompt (ordered by version desc)
    pub fn get_prompt_versions(&self, name: &str) -> DbResult<Vec<TranslationPrompt>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT * FROM translation_prompts
            WHERE name = ? AND is_deleted = 0
            ORDER BY version DESC
            "#,
        )?;

        let prompts = stmt
            .query_map([name], |row| Self::row_to_prompt(row))?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(prompts)
    }

    /// List all prompts - returns only the latest version of each named prompt
    pub fn list_prompts(&self) -> DbResult<Vec<TranslationPrompt>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT p.* FROM translation_prompts p
            INNER JOIN (
                SELECT name, MAX(version) as max_version
                FROM translation_prompts
                WHERE is_deleted = 0
                GROUP BY name
            ) latest ON p.name = latest.name AND p.version = latest.max_version
            WHERE p.is_deleted = 0
            ORDER BY p.name
            "#,
        )?;

        let prompts = stmt
            .query_map([], |row| Self::row_to_prompt(row))?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(prompts)
    }

    /// Delete a prompt (soft delete)
    pub fn delete_prompt(&self, id: &Uuid) -> DbResult<()> {
        let conn = self.db.get()?;
        conn.execute(
            r#"
            UPDATE translation_prompts
            SET is_deleted = 1, updated_at = datetime('now')
            WHERE id = ?
            "#,
            [id.to_string()],
        )?;
        Ok(())
    }

    /// Hard delete a prompt (permanent)
    pub fn hard_delete_prompt(&self, id: &Uuid) -> DbResult<()> {
        let conn = self.db.get()?;
        conn.execute(
            "DELETE FROM translation_prompts WHERE id = ?",
            [id.to_string()],
        )?;
        Ok(())
    }

    /// Duplicate a prompt with a new name
    pub fn duplicate_prompt(&self, id: &Uuid, new_name: String) -> DbResult<TranslationPrompt> {
        // Get the existing prompt
        let existing = self.get_prompt(id)?
            .ok_or_else(|| super::DbError::NotInitialized)?;

        // Create a duplicate with new name
        let duplicate = existing.duplicate(new_name);

        let conn = self.db.get()?;
        let character_ids_json = serde_json::to_string(&duplicate.character_card_ids)
            .unwrap_or_else(|_| "[]".to_string());

        conn.execute(
            r#"
            INSERT INTO translation_prompts
            (id, name, version, model_target, system_prompt, user_template,
             character_card_ids, parent_id, is_deleted, created_at, updated_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
            params![
                duplicate.id.to_string(),
                duplicate.name,
                duplicate.version as i64,
                duplicate.model_target,
                duplicate.system_prompt,
                duplicate.user_template,
                character_ids_json,
                duplicate.parent_id.map(|id| id.to_string()),
                duplicate.is_deleted as i64,
                duplicate.created_at.to_rfc3339(),
                duplicate.updated_at.to_rfc3339(),
            ],
        )?;

        Ok(duplicate)
    }

    /// Restore a soft-deleted prompt
    pub fn restore_prompt(&self, id: &Uuid) -> DbResult<()> {
        let conn = self.db.get()?;
        conn.execute(
            r#"
            UPDATE translation_prompts
            SET is_deleted = 0, updated_at = datetime('now')
            WHERE id = ?
            "#,
            [id.to_string()],
        )?;
        Ok(())
    }

    /// Get the latest version of a prompt by name
    pub fn get_latest_by_name(&self, name: &str) -> DbResult<Option<TranslationPrompt>> {
        let conn = self.db.get()?;
        let result = conn
            .query_row(
                r#"
                SELECT * FROM translation_prompts
                WHERE name = ? AND is_deleted = 0
                ORDER BY version DESC
                LIMIT 1
                "#,
                [name],
                |row| Self::row_to_prompt(row),
            )
            .optional()?;
        Ok(result)
    }

    /// Check if a prompt name already exists
    pub fn name_exists(&self, name: &str) -> DbResult<bool> {
        let conn = self.db.get()?;
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM translation_prompts WHERE name = ? AND is_deleted = 0",
            [name],
            |row| row.get(0),
        )?;
        Ok(count > 0)
    }

    // =========================================================
    // Helper functions
    // =========================================================

    fn row_to_prompt(row: &Row) -> rusqlite::Result<TranslationPrompt> {
        let character_ids_json: String = row.get(6)?;
        let character_card_ids: Vec<Uuid> = serde_json::from_str(&character_ids_json)
            .unwrap_or_default();

        Ok(TranslationPrompt {
            id: Uuid::parse_str(&row.get::<_, String>(0)?).unwrap(),
            name: row.get(1)?,
            version: row.get::<_, i64>(2)? as u32,
            model_target: row.get(3)?,
            system_prompt: row.get(4)?,
            user_template: row.get(5)?,
            character_card_ids,
            parent_id: row
                .get::<_, Option<String>>(7)?
                .and_then(|s| Uuid::parse_str(&s).ok()),
            is_deleted: row.get::<_, i64>(8)? != 0,
            created_at: chrono::DateTime::parse_from_rfc3339(&row.get::<_, String>(9)?)
                .unwrap()
                .with_timezone(&chrono::Utc),
            updated_at: chrono::DateTime::parse_from_rfc3339(&row.get::<_, String>(10)?)
                .unwrap()
                .with_timezone(&chrono::Utc),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup_db() -> Database {
        let db = Database::in_memory().unwrap();
        // Run migration to add translation_prompts table
        let conn = db.get().unwrap();
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS translation_prompts (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                version INTEGER NOT NULL DEFAULT 1,
                model_target TEXT,
                system_prompt TEXT NOT NULL,
                user_template TEXT NOT NULL,
                character_card_ids TEXT NOT NULL DEFAULT '[]',
                parent_id TEXT,
                is_deleted INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL DEFAULT (datetime('now')),
                updated_at TEXT NOT NULL DEFAULT (datetime('now')),
                FOREIGN KEY (parent_id) REFERENCES translation_prompts(id) ON DELETE SET NULL
            );
            CREATE INDEX IF NOT EXISTS idx_prompt_name ON translation_prompts(name);
            CREATE INDEX IF NOT EXISTS idx_prompt_version ON translation_prompts(name, version);
            "#,
        )
        .unwrap();
        db
    }

    #[test]
    fn test_create_prompt() {
        let db = setup_db();
        let repo = PromptRepository::new(&db);

        let prompt = repo
            .create_prompt(
                "Test Prompt".to_string(),
                Some("gpt-4".to_string()),
                "You are a translator.".to_string(),
                "Translate: {source}".to_string(),
                vec![],
            )
            .unwrap();

        assert_eq!(prompt.name, "Test Prompt");
        assert_eq!(prompt.version, 1);

        let loaded = repo.get_prompt(&prompt.id).unwrap().unwrap();
        assert_eq!(loaded.name, "Test Prompt");
    }

    #[test]
    fn test_update_creates_version() {
        let db = setup_db();
        let repo = PromptRepository::new(&db);

        let prompt = repo
            .create_prompt(
                "Test Prompt".to_string(),
                Some("gpt-4".to_string()),
                "System v1".to_string(),
                "Template v1".to_string(),
                vec![],
            )
            .unwrap();

        let updated = repo
            .update_prompt(
                &prompt.id,
                Some("gpt-4-turbo".to_string()),
                "System v2".to_string(),
                "Template v2".to_string(),
                vec![],
            )
            .unwrap();

        assert_eq!(updated.version, 2);
        assert_eq!(updated.parent_id, Some(prompt.id));

        // Get all versions
        let versions = repo.get_prompt_versions("Test Prompt").unwrap();
        assert_eq!(versions.len(), 2);
        assert_eq!(versions[0].version, 2); // Latest first
        assert_eq!(versions[1].version, 1);
    }

    #[test]
    fn test_list_prompts_latest_only() {
        let db = setup_db();
        let repo = PromptRepository::new(&db);

        let prompt = repo
            .create_prompt(
                "Test Prompt".to_string(),
                Some("gpt-4".to_string()),
                "System v1".to_string(),
                "Template v1".to_string(),
                vec![],
            )
            .unwrap();

        let _v2 = repo
            .update_prompt(
                &prompt.id,
                Some("gpt-4-turbo".to_string()),
                "System v2".to_string(),
                "Template v2".to_string(),
                vec![],
            )
            .unwrap();

        let prompts = repo.list_prompts().unwrap();
        assert_eq!(prompts.len(), 1);
        assert_eq!(prompts[0].version, 2); // Should be latest version
    }

    #[test]
    fn test_soft_delete() {
        let db = setup_db();
        let repo = PromptRepository::new(&db);

        let prompt = repo
            .create_prompt(
                "Test".to_string(),
                None,
                "System".to_string(),
                "Template".to_string(),
                vec![],
            )
            .unwrap();

        repo.delete_prompt(&prompt.id).unwrap();

        // Should not be found
        let result = repo.get_prompt(&prompt.id).unwrap();
        assert!(result.is_none());

        // Restore it
        repo.restore_prompt(&prompt.id).unwrap();
        let result = repo.get_prompt(&prompt.id).unwrap();
        assert!(result.is_some());
    }

    #[test]
    fn test_duplicate() {
        let db = setup_db();
        let repo = PromptRepository::new(&db);

        let prompt = repo
            .create_prompt(
                "Original".to_string(),
                Some("gpt-4".to_string()),
                "System".to_string(),
                "Template {source}".to_string(),
                vec![],
            )
            .unwrap();

        let duplicate = repo
            .duplicate_prompt(&prompt.id, "Copy of Original".to_string())
            .unwrap();

        assert_eq!(duplicate.name, "Copy of Original");
        assert_eq!(duplicate.version, 1);
        assert!(duplicate.parent_id.is_none());
        assert_eq!(duplicate.system_prompt, prompt.system_prompt);
    }
}
