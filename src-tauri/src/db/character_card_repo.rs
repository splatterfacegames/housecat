//! Character Card Repository
//!
//! Manages character cards (voice profiles) for translation projects.
//! Character cards define voice, tone, and vocabulary preferences for specific characters
//! or narrative voices in translation work.

use chrono::{DateTime, Utc};
use rusqlite::{params, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{Database, DbResult};

// ============================================================
// Structs
// ============================================================

/// A group of character cards (e.g., "Project Alpha Characters", "Fantasy Series")
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterCardGroup {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl CharacterCardGroup {
    pub fn new(name: String, description: Option<String>) -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::new_v4(),
            name,
            description,
            created_at: now,
            updated_at: now,
        }
    }
}

/// A character card representing a voice profile for translation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterCard {
    pub id: Uuid,
    pub group_id: Option<Uuid>,
    pub name: String,
    /// JSON string containing voice profile data (tone, formality, style, etc.)
    pub voice_profile: String,
    /// Free-form notes about vocabulary preferences
    pub vocabulary_notes: Option<String>,
    /// JSON array of segment IDs that serve as examples
    pub example_segment_ids: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl CharacterCard {
    pub fn new(
        group_id: Option<Uuid>,
        name: String,
        voice_profile: String,
        vocabulary_notes: Option<String>,
        example_segment_ids: String,
    ) -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::new_v4(),
            group_id,
            name,
            voice_profile,
            vocabulary_notes,
            example_segment_ids,
            created_at: now,
            updated_at: now,
        }
    }
}

// ============================================================
// Repository
// ============================================================

/// Character Card Repository
pub struct CharacterCardRepository<'a> {
    db: &'a Database,
}

impl<'a> CharacterCardRepository<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    // =========================================================
    // Character Card Group CRUD
    // =========================================================

    /// Create a new character card group
    pub fn create_group(&self, name: String, description: Option<String>) -> DbResult<CharacterCardGroup> {
        let group = CharacterCardGroup::new(name, description);
        let conn = self.db.get()?;

        conn.execute(
            r#"
            INSERT INTO character_card_groups
            (id, name, description, created_at, updated_at)
            VALUES (?, ?, ?, ?, ?)
            "#,
            params![
                group.id.to_string(),
                group.name,
                group.description,
                group.created_at.to_rfc3339(),
                group.updated_at.to_rfc3339(),
            ],
        )?;

        Ok(group)
    }

    /// Update a character card group
    pub fn update_group(&self, id: &Uuid, name: String, description: Option<String>) -> DbResult<()> {
        let conn = self.db.get()?;
        let now = Utc::now();

        conn.execute(
            r#"
            UPDATE character_card_groups
            SET name = ?, description = ?, updated_at = ?
            WHERE id = ?
            "#,
            params![
                name,
                description,
                now.to_rfc3339(),
                id.to_string(),
            ],
        )?;

        Ok(())
    }

    /// Delete a character card group (cards in the group will have their group_id set to NULL)
    pub fn delete_group(&self, id: &Uuid) -> DbResult<()> {
        let conn = self.db.get()?;

        // First, set group_id to NULL for all cards in this group
        conn.execute(
            "UPDATE character_cards SET group_id = NULL WHERE group_id = ?",
            [id.to_string()],
        )?;

        // Then delete the group
        conn.execute(
            "DELETE FROM character_card_groups WHERE id = ?",
            [id.to_string()],
        )?;

        Ok(())
    }

    /// Get a character card group by ID
    pub fn get_group(&self, id: &Uuid) -> DbResult<Option<CharacterCardGroup>> {
        let conn = self.db.get()?;
        let result = conn
            .query_row(
                "SELECT * FROM character_card_groups WHERE id = ?",
                [id.to_string()],
                |row| Self::row_to_group(row),
            )
            .optional()?;
        Ok(result)
    }

    /// List all character card groups
    pub fn list_groups(&self) -> DbResult<Vec<CharacterCardGroup>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare("SELECT * FROM character_card_groups ORDER BY name")?;
        let groups = stmt
            .query_map([], |row| Self::row_to_group(row))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(groups)
    }

    // =========================================================
    // Character Card CRUD
    // =========================================================

    /// Create a new character card
    pub fn create_card(
        &self,
        group_id: Option<Uuid>,
        name: String,
        voice_profile: String,
        vocabulary_notes: Option<String>,
        example_segment_ids: String,
    ) -> DbResult<CharacterCard> {
        let card = CharacterCard::new(group_id, name, voice_profile, vocabulary_notes, example_segment_ids);
        let conn = self.db.get()?;

        conn.execute(
            r#"
            INSERT INTO character_cards
            (id, group_id, name, voice_profile, vocabulary_notes, example_segment_ids, created_at, updated_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?)
            "#,
            params![
                card.id.to_string(),
                card.group_id.map(|id| id.to_string()),
                card.name,
                card.voice_profile,
                card.vocabulary_notes,
                card.example_segment_ids,
                card.created_at.to_rfc3339(),
                card.updated_at.to_rfc3339(),
            ],
        )?;

        Ok(card)
    }

    /// Update a character card
    pub fn update_card(
        &self,
        id: &Uuid,
        group_id: Option<Uuid>,
        name: String,
        voice_profile: String,
        vocabulary_notes: Option<String>,
        example_segment_ids: String,
    ) -> DbResult<()> {
        let conn = self.db.get()?;
        let now = Utc::now();

        conn.execute(
            r#"
            UPDATE character_cards
            SET group_id = ?, name = ?, voice_profile = ?, vocabulary_notes = ?,
                example_segment_ids = ?, updated_at = ?
            WHERE id = ?
            "#,
            params![
                group_id.map(|id| id.to_string()),
                name,
                voice_profile,
                vocabulary_notes,
                example_segment_ids,
                now.to_rfc3339(),
                id.to_string(),
            ],
        )?;

        Ok(())
    }

    /// Delete a character card
    pub fn delete_card(&self, id: &Uuid) -> DbResult<()> {
        let conn = self.db.get()?;

        // First, remove all project associations
        conn.execute(
            "DELETE FROM project_character_cards WHERE character_card_id = ?",
            [id.to_string()],
        )?;

        // Then delete the card
        conn.execute(
            "DELETE FROM character_cards WHERE id = ?",
            [id.to_string()],
        )?;

        Ok(())
    }

    /// Get a character card by ID
    pub fn get_card(&self, id: &Uuid) -> DbResult<Option<CharacterCard>> {
        let conn = self.db.get()?;
        let result = conn
            .query_row(
                "SELECT * FROM character_cards WHERE id = ?",
                [id.to_string()],
                |row| Self::row_to_card(row),
            )
            .optional()?;
        Ok(result)
    }

    /// List character cards, optionally filtered by group
    pub fn list_cards(&self, group_id: Option<Uuid>) -> DbResult<Vec<CharacterCard>> {
        let conn = self.db.get()?;

        match group_id {
            Some(gid) => {
                let mut stmt = conn.prepare(
                    "SELECT * FROM character_cards WHERE group_id = ? ORDER BY name",
                )?;
                let cards = stmt
                    .query_map([gid.to_string()], |row| Self::row_to_card(row))?
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(cards)
            }
            None => {
                let mut stmt = conn.prepare("SELECT * FROM character_cards ORDER BY name")?;
                let cards = stmt
                    .query_map([], |row| Self::row_to_card(row))?
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(cards)
            }
        }
    }

    /// List character cards assigned to a project
    pub fn list_cards_for_project(&self, project_id: &Uuid) -> DbResult<Vec<CharacterCard>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT cc.* FROM character_cards cc
            INNER JOIN project_character_cards pcc ON cc.id = pcc.character_card_id
            WHERE pcc.project_id = ?
            ORDER BY cc.name
            "#,
        )?;

        let cards = stmt
            .query_map([project_id.to_string()], |row| Self::row_to_card(row))?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(cards)
    }

    // =========================================================
    // Project-Card Links
    // =========================================================

    /// Assign a character card to a project
    pub fn assign_card_to_project(&self, project_id: &Uuid, character_card_id: &Uuid) -> DbResult<()> {
        let conn = self.db.get()?;

        conn.execute(
            r#"
            INSERT OR IGNORE INTO project_character_cards (project_id, character_card_id)
            VALUES (?, ?)
            "#,
            params![
                project_id.to_string(),
                character_card_id.to_string(),
            ],
        )?;

        Ok(())
    }

    /// Unassign a character card from a project
    pub fn unassign_card_from_project(&self, project_id: &Uuid, character_card_id: &Uuid) -> DbResult<()> {
        let conn = self.db.get()?;

        conn.execute(
            "DELETE FROM project_character_cards WHERE project_id = ? AND character_card_id = ?",
            params![project_id.to_string(), character_card_id.to_string()],
        )?;

        Ok(())
    }

    /// Get list of project IDs that have a character card assigned
    pub fn get_projects_for_card(&self, character_card_id: &Uuid) -> DbResult<Vec<Uuid>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare(
            "SELECT project_id FROM project_character_cards WHERE character_card_id = ?",
        )?;

        let ids = stmt
            .query_map([character_card_id.to_string()], |row| {
                let id_str: String = row.get(0)?;
                Ok(Uuid::parse_str(&id_str).unwrap())
            })?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(ids)
    }

    // =========================================================
    // Helper functions
    // =========================================================

    fn row_to_group(row: &Row) -> rusqlite::Result<CharacterCardGroup> {
        Ok(CharacterCardGroup {
            id: Uuid::parse_str(&row.get::<_, String>(0)?).unwrap(),
            name: row.get(1)?,
            description: row.get(2)?,
            created_at: chrono::DateTime::parse_from_rfc3339(&row.get::<_, String>(3)?)
                .unwrap()
                .with_timezone(&chrono::Utc),
            updated_at: chrono::DateTime::parse_from_rfc3339(&row.get::<_, String>(4)?)
                .unwrap()
                .with_timezone(&chrono::Utc),
        })
    }

    fn row_to_card(row: &Row) -> rusqlite::Result<CharacterCard> {
        Ok(CharacterCard {
            id: Uuid::parse_str(&row.get::<_, String>(0)?).unwrap(),
            group_id: row.get::<_, Option<String>>(1)?
                .and_then(|s| Uuid::parse_str(&s).ok()),
            name: row.get(2)?,
            voice_profile: row.get(3)?,
            vocabulary_notes: row.get(4)?,
            example_segment_ids: row.get::<_, Option<String>>(5)?.unwrap_or_else(|| "[]".to_string()),
            created_at: chrono::DateTime::parse_from_rfc3339(&row.get::<_, String>(6)?)
                .unwrap()
                .with_timezone(&chrono::Utc),
            updated_at: chrono::DateTime::parse_from_rfc3339(&row.get::<_, String>(7)?)
                .unwrap()
                .with_timezone(&chrono::Utc),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_group_crud() {
        let db = Database::in_memory().unwrap();

        // Run migrations to create tables
        {
            let mut conn = db.get().unwrap();
            crate::db::migrations::migrate(&mut conn).unwrap();
        }

        let repo = CharacterCardRepository::new(&db);

        // Create group
        let group = repo.create_group(
            "Test Group".to_string(),
            Some("Test description".to_string()),
        ).unwrap();

        assert_eq!(group.name, "Test Group");
        assert_eq!(group.description, Some("Test description".to_string()));

        // Get group
        let loaded = repo.get_group(&group.id).unwrap().unwrap();
        assert_eq!(loaded.name, "Test Group");

        // Update group
        repo.update_group(&group.id, "Updated Group".to_string(), None).unwrap();
        let updated = repo.get_group(&group.id).unwrap().unwrap();
        assert_eq!(updated.name, "Updated Group");
        assert_eq!(updated.description, None);

        // List groups
        let groups = repo.list_groups().unwrap();
        assert_eq!(groups.len(), 1);

        // Delete group
        repo.delete_group(&group.id).unwrap();
        let deleted = repo.get_group(&group.id).unwrap();
        assert!(deleted.is_none());
    }

    #[test]
    fn test_card_crud() {
        let db = Database::in_memory().unwrap();

        // Run migrations to create tables
        {
            let mut conn = db.get().unwrap();
            crate::db::migrations::migrate(&mut conn).unwrap();
        }

        let repo = CharacterCardRepository::new(&db);

        // Create card without group
        let card = repo.create_card(
            None,
            "Hero Character".to_string(),
            r#"{"tone": "heroic", "formality": 3}"#.to_string(),
            Some("Uses archaic vocabulary".to_string()),
            "[]".to_string(),
        ).unwrap();

        assert_eq!(card.name, "Hero Character");
        assert!(card.group_id.is_none());

        // Get card
        let loaded = repo.get_card(&card.id).unwrap().unwrap();
        assert_eq!(loaded.name, "Hero Character");

        // Update card
        repo.update_card(
            &card.id,
            None,
            "Updated Hero".to_string(),
            r#"{"tone": "noble"}"#.to_string(),
            None,
            r#"["seg1", "seg2"]"#.to_string(),
        ).unwrap();

        let updated = repo.get_card(&card.id).unwrap().unwrap();
        assert_eq!(updated.name, "Updated Hero");
        assert!(updated.vocabulary_notes.is_none());

        // List all cards
        let cards = repo.list_cards(None).unwrap();
        assert_eq!(cards.len(), 1);

        // Delete card
        repo.delete_card(&card.id).unwrap();
        let deleted = repo.get_card(&card.id).unwrap();
        assert!(deleted.is_none());
    }

    #[test]
    fn test_card_with_group() {
        let db = Database::in_memory().unwrap();

        // Run migrations to create tables
        {
            let mut conn = db.get().unwrap();
            crate::db::migrations::migrate(&mut conn).unwrap();
        }

        let repo = CharacterCardRepository::new(&db);

        // Create group
        let group = repo.create_group("RPG Characters".to_string(), None).unwrap();

        // Create card in group
        let card = repo.create_card(
            Some(group.id),
            "Warrior".to_string(),
            r#"{}"#.to_string(),
            None,
            "[]".to_string(),
        ).unwrap();

        assert_eq!(card.group_id, Some(group.id));

        // List cards by group
        let cards = repo.list_cards(Some(group.id)).unwrap();
        assert_eq!(cards.len(), 1);

        // Delete group - card should remain but with group_id = NULL
        repo.delete_group(&group.id).unwrap();
        let orphaned = repo.get_card(&card.id).unwrap().unwrap();
        assert!(orphaned.group_id.is_none());
    }
}
