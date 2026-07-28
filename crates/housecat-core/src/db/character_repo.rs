//! Character repository (schema v5 voice model)
//!
//! Owns the four tables that describe *who is speaking*:
//!
//! - `characters`         — library-global identities, keyed by a portable slug
//! - `character_phases`   — the narrative phases that actually carry voice
//! - `character_aliases`  — speaker tag → character resolution
//! - `project_characters` — which characters a project uses
//!
//! Deliberately distinct from [`super::CharacterCardRepository`], which owns the
//! older `character_cards` tables; see locked decision 2 of the milestone plan.
//!
//! This layer is dumb on purpose. It stores and retrieves; it never infers a
//! character from text and never invents a phase. Policy lives in
//! `services::voice` / `services::character`.

use chrono::Utc;
use rusqlite::{params, OptionalExtension, Row};
use uuid::Uuid;

use crate::models::{
    normalize_alias, CardFormat, Character, CharacterAlias, CharacterPhase, ProjectCharacter,
    VoiceSpec,
};

use super::{parse_db_timestamp, parse_db_uuid, Database, DbResult};

/// Character Repository
pub struct CharacterRepository<'a> {
    db: &'a Database,
}

impl<'a> CharacterRepository<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    // =========================================================
    // Character CRUD
    // =========================================================

    /// Create a character.
    ///
    /// `characters.key` is UNIQUE, so re-creating a character with a key that is
    /// already taken is a constraint error rather than a silent overwrite.
    pub fn create_character(&self, character: &Character) -> DbResult<()> {
        let conn = self.db.get()?;

        conn.execute(
            r#"
            INSERT INTO characters
            (id, key, name, series, description, is_placeholder, default_phase_id, notes,
             created_at, updated_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
            params![
                character.id.to_string(),
                character.key,
                character.name,
                character.series,
                character.description,
                character.is_placeholder,
                character.default_phase_id.map(|id| id.to_string()),
                character.notes,
                character.created_at.to_rfc3339(),
                character.updated_at.to_rfc3339(),
            ],
        )?;

        Ok(())
    }

    /// Update a character. `updated_at` is stamped here, not taken from the
    /// struct, so a caller cannot forget to bump it.
    pub fn update_character(&self, character: &Character) -> DbResult<()> {
        let conn = self.db.get()?;

        conn.execute(
            r#"
            UPDATE characters
            SET key = ?, name = ?, series = ?, description = ?, is_placeholder = ?,
                default_phase_id = ?, notes = ?, updated_at = ?
            WHERE id = ?
            "#,
            params![
                character.key,
                character.name,
                character.series,
                character.description,
                character.is_placeholder,
                character.default_phase_id.map(|id| id.to_string()),
                character.notes,
                Utc::now().to_rfc3339(),
                character.id.to_string(),
            ],
        )?;

        Ok(())
    }

    /// Delete a character.
    ///
    /// Phases, aliases, project links and phase boundaries cascade away, and
    /// `segments.speaker_id` / `segments.phase_id` are set to NULL by their
    /// foreign keys. The matching `*_source` columns carry no foreign key, so
    /// they are cleared here — otherwise a segment would claim it was attributed
    /// by an alias while having no speaker at all.
    pub fn delete_character(&self, id: &Uuid) -> DbResult<()> {
        let mut conn = self.db.get()?;
        let tx = conn.transaction()?;

        // Must run before the DELETE: afterwards the ids are already NULL.
        tx.execute(
            "UPDATE segments SET speaker_source = NULL WHERE speaker_id = ?",
            [id.to_string()],
        )?;
        tx.execute(
            r#"
            UPDATE segments SET phase_source = NULL
            WHERE phase_id IN (SELECT id FROM character_phases WHERE character_id = ?)
            "#,
            [id.to_string()],
        )?;
        tx.execute("DELETE FROM characters WHERE id = ?", [id.to_string()])?;

        tx.commit()?;
        Ok(())
    }

    /// Get a character by id.
    pub fn get_character(&self, id: &Uuid) -> DbResult<Option<Character>> {
        let conn = self.db.get()?;
        let result = conn
            .query_row(
                "SELECT * FROM characters WHERE id = ?",
                [id.to_string()],
                |row| Self::row_to_character(row),
            )
            .optional()?;
        Ok(result)
    }

    /// Get a character by its portable key — the key that TUs carry in
    /// `voice_character_key`.
    pub fn get_character_by_key(&self, key: &str) -> DbResult<Option<Character>> {
        let conn = self.db.get()?;
        let result = conn
            .query_row(
                "SELECT * FROM characters WHERE key = ?",
                [key],
                |row| Self::row_to_character(row),
            )
            .optional()?;
        Ok(result)
    }

    /// List every character in the library.
    pub fn list_characters(&self) -> DbResult<Vec<Character>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare("SELECT * FROM characters ORDER BY name")?;
        let characters = stmt
            .query_map([], |row| Self::row_to_character(row))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(characters)
    }

    /// List the characters linked into a project.
    pub fn list_characters_for_project(&self, project_id: &Uuid) -> DbResult<Vec<Character>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT c.* FROM characters c
            INNER JOIN project_characters pc ON pc.character_id = c.id
            WHERE pc.project_id = ?
            ORDER BY c.name
            "#,
        )?;
        let characters = stmt
            .query_map([project_id.to_string()], |row| Self::row_to_character(row))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(characters)
    }

    // =========================================================
    // Character Phase CRUD
    // =========================================================

    /// Create a phase. `(character_id, key)` is UNIQUE.
    pub fn create_phase(&self, phase: &CharacterPhase) -> DbResult<()> {
        let conn = self.db.get()?;
        let example_ids_json = serde_json::to_string(&phase.example_segment_ids)
            .unwrap_or_else(|_| "[]".to_string());
        let voice_spec_json = phase
            .voice_spec
            .as_ref()
            .and_then(|s| serde_json::to_string(s).ok());

        conn.execute(
            r#"
            INSERT INTO character_phases
            (id, character_id, key, phase_index, name, description, card_format, card_json,
             voice_spec, example_segment_ids, legacy_file_id, created_at, updated_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
            params![
                phase.id.to_string(),
                phase.character_id.to_string(),
                phase.key,
                phase.phase_index,
                phase.name,
                phase.description,
                phase.card_format.map(|f| f.as_str()),
                phase.card_json,
                voice_spec_json,
                example_ids_json,
                phase.legacy_file_id,
                phase.created_at.to_rfc3339(),
                phase.updated_at.to_rfc3339(),
            ],
        )?;

        Ok(())
    }

    /// Update a phase. `card_json` is written back verbatim: an imported card is
    /// never rewritten, so it can always be re-distilled or exported unchanged.
    pub fn update_phase(&self, phase: &CharacterPhase) -> DbResult<()> {
        let conn = self.db.get()?;
        let example_ids_json = serde_json::to_string(&phase.example_segment_ids)
            .unwrap_or_else(|_| "[]".to_string());
        let voice_spec_json = phase
            .voice_spec
            .as_ref()
            .and_then(|s| serde_json::to_string(s).ok());

        conn.execute(
            r#"
            UPDATE character_phases
            SET key = ?, phase_index = ?, name = ?, description = ?, card_format = ?,
                card_json = ?, voice_spec = ?, example_segment_ids = ?, legacy_file_id = ?,
                updated_at = ?
            WHERE id = ?
            "#,
            params![
                phase.key,
                phase.phase_index,
                phase.name,
                phase.description,
                phase.card_format.map(|f| f.as_str()),
                phase.card_json,
                voice_spec_json,
                example_ids_json,
                phase.legacy_file_id,
                Utc::now().to_rfc3339(),
                phase.id.to_string(),
            ],
        )?;

        Ok(())
    }

    /// Delete a phase.
    ///
    /// `characters.default_phase_id` deliberately carries no foreign key (it
    /// would be circular), so it is cleared by hand here.
    pub fn delete_phase(&self, id: &Uuid) -> DbResult<()> {
        let mut conn = self.db.get()?;
        let tx = conn.transaction()?;

        tx.execute(
            "UPDATE segments SET phase_source = NULL WHERE phase_id = ?",
            [id.to_string()],
        )?;
        tx.execute(
            "UPDATE characters SET default_phase_id = NULL WHERE default_phase_id = ?",
            [id.to_string()],
        )?;
        tx.execute("DELETE FROM character_phases WHERE id = ?", [id.to_string()])?;

        tx.commit()?;
        Ok(())
    }

    /// Get a phase by id.
    pub fn get_phase(&self, id: &Uuid) -> DbResult<Option<CharacterPhase>> {
        let conn = self.db.get()?;
        let result = conn
            .query_row(
                "SELECT * FROM character_phases WHERE id = ?",
                [id.to_string()],
                |row| Self::row_to_phase(row),
            )
            .optional()?;
        Ok(result)
    }

    /// Get a phase by its portable key within a character — the pair that TUs
    /// carry in `(voice_character_key, voice_phase_key)`.
    pub fn get_phase_by_key(&self, character_id: &Uuid, key: &str) -> DbResult<Option<CharacterPhase>> {
        let conn = self.db.get()?;
        let result = conn
            .query_row(
                "SELECT * FROM character_phases WHERE character_id = ? AND key = ?",
                params![character_id.to_string(), key],
                |row| Self::row_to_phase(row),
            )
            .optional()?;
        Ok(result)
    }

    /// Look up a phase by the short id of the `.housecat/characters` file it was
    /// ingested from, so a re-ingest remaps instead of duplicating.
    pub fn get_phase_by_legacy_file_id(&self, legacy_file_id: &str) -> DbResult<Option<CharacterPhase>> {
        let conn = self.db.get()?;
        let result = conn
            .query_row(
                "SELECT * FROM character_phases WHERE legacy_file_id = ?",
                [legacy_file_id],
                |row| Self::row_to_phase(row),
            )
            .optional()?;
        Ok(result)
    }

    /// List a character's phases in narrative order.
    ///
    /// `phase_index` carries no uniqueness constraint (reordering would
    /// otherwise need a transient collision), so ordering is `(phase_index,
    /// name)` and is advisory.
    pub fn list_phases(&self, character_id: &Uuid) -> DbResult<Vec<CharacterPhase>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare(
            "SELECT * FROM character_phases WHERE character_id = ? ORDER BY phase_index, name",
        )?;
        let phases = stmt
            .query_map([character_id.to_string()], |row| Self::row_to_phase(row))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(phases)
    }

    // =========================================================
    // Aliases
    // =========================================================

    /// Add an alias. A `project_id` of `None` makes it apply in every project.
    ///
    /// A unique index on `(IFNULL(project_id, ''), alias_normalized)` guarantees
    /// one tag resolves to at most one character, so a clashing alias is a
    /// constraint error rather than an ambiguity to resolve later.
    pub fn add_alias(&self, alias: &CharacterAlias) -> DbResult<()> {
        let conn = self.db.get()?;

        conn.execute(
            r#"
            INSERT INTO character_aliases
            (id, character_id, project_id, alias, alias_normalized, created_at)
            VALUES (?, ?, ?, ?, ?, ?)
            "#,
            params![
                alias.id.to_string(),
                alias.character_id.to_string(),
                alias.project_id.map(|id| id.to_string()),
                alias.alias,
                alias.alias_normalized,
                alias.created_at.to_rfc3339(),
            ],
        )?;

        Ok(())
    }

    /// Delete an alias by id.
    pub fn delete_alias(&self, id: &Uuid) -> DbResult<()> {
        let conn = self.db.get()?;
        conn.execute("DELETE FROM character_aliases WHERE id = ?", [id.to_string()])?;
        Ok(())
    }

    /// List every alias of a character, global ones included.
    pub fn list_aliases(&self, character_id: &Uuid) -> DbResult<Vec<CharacterAlias>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare(
            "SELECT * FROM character_aliases WHERE character_id = ? ORDER BY alias_normalized",
        )?;
        let aliases = stmt
            .query_map([character_id.to_string()], |row| Self::row_to_alias(row))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(aliases)
    }

    /// List the aliases that are in force in a project: the project's own plus
    /// every global one.
    pub fn list_aliases_for_project(&self, project_id: &Uuid) -> DbResult<Vec<CharacterAlias>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT * FROM character_aliases
            WHERE project_id = ? OR project_id IS NULL
            ORDER BY alias_normalized
            "#,
        )?;
        let aliases = stmt
            .query_map([project_id.to_string()], |row| Self::row_to_alias(row))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(aliases)
    }

    /// Resolve a raw speaker tag to a character within a project.
    ///
    /// The tag is normalized here with [`normalize_alias`], the same function
    /// that produced `alias_normalized`, so lookup and storage can never drift.
    ///
    /// A project-scoped alias wins over a global one for the same tag; that is
    /// the only ambiguity the unique index permits. Returns `None` when nothing
    /// matches — an unresolved tag becomes work-queue material, never a guess.
    pub fn resolve_speaker(&self, project_id: &Uuid, speaker_raw: &str) -> DbResult<Option<Character>> {
        let normalized = normalize_alias(speaker_raw);
        if normalized.is_empty() {
            return Ok(None);
        }

        let conn = self.db.get()?;
        let result = conn
            .query_row(
                r#"
                SELECT c.* FROM character_aliases ca
                INNER JOIN characters c ON c.id = ca.character_id
                WHERE ca.alias_normalized = ?
                  AND (ca.project_id = ? OR ca.project_id IS NULL)
                ORDER BY CASE WHEN ca.project_id IS NULL THEN 1 ELSE 0 END
                LIMIT 1
                "#,
                params![normalized, project_id.to_string()],
                |row| Self::row_to_character(row),
            )
            .optional()?;
        Ok(result)
    }

    // =========================================================
    // Project-Character Links
    // =========================================================

    /// Link a character into a project, optionally with a project-specific
    /// default phase. Re-linking updates the default phase rather than failing.
    pub fn link_character_to_project(
        &self,
        project_id: &Uuid,
        character_id: &Uuid,
        default_phase_id: Option<&Uuid>,
    ) -> DbResult<()> {
        let conn = self.db.get()?;

        conn.execute(
            r#"
            INSERT INTO project_characters (project_id, character_id, default_phase_id)
            VALUES (?, ?, ?)
            ON CONFLICT (project_id, character_id)
            DO UPDATE SET default_phase_id = excluded.default_phase_id
            "#,
            params![
                project_id.to_string(),
                character_id.to_string(),
                default_phase_id.map(|id| id.to_string()),
            ],
        )?;

        Ok(())
    }

    /// Unlink a character from a project. The character itself survives — it is
    /// library-global.
    pub fn unlink_character_from_project(&self, project_id: &Uuid, character_id: &Uuid) -> DbResult<()> {
        let conn = self.db.get()?;
        conn.execute(
            "DELETE FROM project_characters WHERE project_id = ? AND character_id = ?",
            params![project_id.to_string(), character_id.to_string()],
        )?;
        Ok(())
    }

    /// Get one project-character link.
    pub fn get_project_character(
        &self,
        project_id: &Uuid,
        character_id: &Uuid,
    ) -> DbResult<Option<ProjectCharacter>> {
        let conn = self.db.get()?;
        let result = conn
            .query_row(
                "SELECT * FROM project_characters WHERE project_id = ? AND character_id = ?",
                params![project_id.to_string(), character_id.to_string()],
                |row| Self::row_to_project_character(row),
            )
            .optional()?;
        Ok(result)
    }

    /// List every character link in a project.
    pub fn list_project_characters(&self, project_id: &Uuid) -> DbResult<Vec<ProjectCharacter>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare(
            "SELECT * FROM project_characters WHERE project_id = ?",
        )?;
        let links = stmt
            .query_map([project_id.to_string()], |row| Self::row_to_project_character(row))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(links)
    }

    // =========================================================
    // Helper functions
    // =========================================================

    fn row_to_character(row: &Row) -> rusqlite::Result<Character> {
        Ok(Character {
            id: parse_db_uuid(&row.get::<_, String>("id")?)?,
            key: row.get("key")?,
            name: row.get("name")?,
            series: row.get("series")?,
            description: row.get("description")?,
            is_placeholder: row.get("is_placeholder")?,
            default_phase_id: row
                .get::<_, Option<String>>("default_phase_id")?
                .and_then(|s| Uuid::parse_str(&s).ok()),
            notes: row.get("notes")?,
            created_at: parse_db_timestamp(&row.get::<_, String>("created_at")?),
            updated_at: parse_db_timestamp(&row.get::<_, String>("updated_at")?),
        })
    }

    fn row_to_phase(row: &Row) -> rusqlite::Result<CharacterPhase> {
        let example_segment_ids: Vec<String> = row
            .get::<_, Option<String>>("example_segment_ids")?
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        let voice_spec: Option<VoiceSpec> = row
            .get::<_, Option<String>>("voice_spec")?
            .and_then(|s| serde_json::from_str(&s).ok());

        Ok(CharacterPhase {
            id: parse_db_uuid(&row.get::<_, String>("id")?)?,
            character_id: parse_db_uuid(&row.get::<_, String>("character_id")?)?,
            key: row.get("key")?,
            phase_index: row.get::<_, i64>("phase_index")? as i32,
            name: row.get("name")?,
            description: row.get("description")?,
            // An unrecognised card_format reads back as None rather than a
            // guess; the verbatim card_json is still there to re-import from.
            card_format: row
                .get::<_, Option<String>>("card_format")?
                .and_then(|s| CardFormat::from_db_str(&s)),
            card_json: row.get("card_json")?,
            voice_spec,
            example_segment_ids,
            legacy_file_id: row.get("legacy_file_id")?,
            created_at: parse_db_timestamp(&row.get::<_, String>("created_at")?),
            updated_at: parse_db_timestamp(&row.get::<_, String>("updated_at")?),
        })
    }

    fn row_to_alias(row: &Row) -> rusqlite::Result<CharacterAlias> {
        Ok(CharacterAlias {
            id: parse_db_uuid(&row.get::<_, String>("id")?)?,
            character_id: parse_db_uuid(&row.get::<_, String>("character_id")?)?,
            project_id: row
                .get::<_, Option<String>>("project_id")?
                .and_then(|s| Uuid::parse_str(&s).ok()),
            alias: row.get("alias")?,
            alias_normalized: row.get("alias_normalized")?,
            created_at: parse_db_timestamp(&row.get::<_, String>("created_at")?),
        })
    }

    fn row_to_project_character(row: &Row) -> rusqlite::Result<ProjectCharacter> {
        Ok(ProjectCharacter {
            project_id: parse_db_uuid(&row.get::<_, String>("project_id")?)?,
            character_id: parse_db_uuid(&row.get::<_, String>("character_id")?)?,
            default_phase_id: row
                .get::<_, Option<String>>("default_phase_id")?
                .and_then(|s| Uuid::parse_str(&s).ok()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_support::insert_test_project;

    #[test]
    fn test_character_crud() {
        let db = Database::in_memory().unwrap();
        let repo = CharacterRepository::new(&db);

        let mut character = Character::new("tokimeki-4/miyako".to_string(), "Miyako".to_string());
        character.series = Some("Tokimeki 4".to_string());
        repo.create_character(&character).unwrap();

        let loaded = repo.get_character(&character.id).unwrap().unwrap();
        assert_eq!(loaded.key, "tokimeki-4/miyako");
        assert_eq!(loaded.name, "Miyako");
        assert_eq!(loaded.series, Some("Tokimeki 4".to_string()));
        assert!(!loaded.is_placeholder);

        // Portable-key lookup is what the TM scope resolution will use.
        let by_key = repo.get_character_by_key("tokimeki-4/miyako").unwrap().unwrap();
        assert_eq!(by_key.id, character.id);

        let mut updated = loaded.clone();
        updated.name = "Miyako Amane".to_string();
        updated.is_placeholder = true;
        repo.update_character(&updated).unwrap();
        let reloaded = repo.get_character(&character.id).unwrap().unwrap();
        assert_eq!(reloaded.name, "Miyako Amane");
        assert!(reloaded.is_placeholder);

        assert_eq!(repo.list_characters().unwrap().len(), 1);

        repo.delete_character(&character.id).unwrap();
        assert!(repo.get_character(&character.id).unwrap().is_none());
    }

    #[test]
    fn test_phase_crud_round_trips_card_and_spec() {
        let db = Database::in_memory().unwrap();
        let repo = CharacterRepository::new(&db);

        let character = Character::new("miyako".to_string(), "Miyako".to_string());
        repo.create_character(&character).unwrap();

        let mut phase = CharacterPhase::new(
            character.id,
            "p3-yandere".to_string(),
            "Act 3".to_string(),
            2,
        );
        phase.card_format = Some(CardFormat::SillytavernV2);
        phase.card_json = Some(r#"{"spec":"chara_card_v2"}"#.to_string());
        phase.example_segment_ids = vec!["seg-1".to_string(), "seg-2".to_string()];
        phase.legacy_file_id = Some("a1b2c3d4".to_string());
        phase.voice_spec = Some(VoiceSpec {
            formality: "casual".to_string(),
            ..Default::default()
        });
        repo.create_phase(&phase).unwrap();

        let loaded = repo.get_phase(&phase.id).unwrap().unwrap();
        assert_eq!(loaded.key, "p3-yandere");
        assert_eq!(loaded.phase_index, 2);
        assert_eq!(loaded.card_format, Some(CardFormat::SillytavernV2));
        // The imported card comes back byte-identical.
        assert_eq!(loaded.card_json.as_deref(), Some(r#"{"spec":"chara_card_v2"}"#));
        assert_eq!(loaded.example_segment_ids, vec!["seg-1", "seg-2"]);
        assert_eq!(loaded.legacy_file_id.as_deref(), Some("a1b2c3d4"));
        assert_eq!(loaded.voice_spec.unwrap().formality, "casual");

        // Lookups used by import / re-ingest.
        assert!(repo.get_phase_by_key(&character.id, "p3-yandere").unwrap().is_some());
        assert!(repo.get_phase_by_legacy_file_id("a1b2c3d4").unwrap().is_some());

        // A second phase, listed in narrative order.
        let earlier = CharacterPhase::new(character.id, "p1-shy".to_string(), "Act 1".to_string(), 0);
        repo.create_phase(&earlier).unwrap();
        let phases = repo.list_phases(&character.id).unwrap();
        assert_eq!(phases.len(), 2);
        assert_eq!(phases[0].key, "p1-shy");
        assert_eq!(phases[1].key, "p3-yandere");

        repo.delete_phase(&phase.id).unwrap();
        assert!(repo.get_phase(&phase.id).unwrap().is_none());
    }

    #[test]
    fn test_phase_key_is_unique_per_character() {
        let db = Database::in_memory().unwrap();
        let repo = CharacterRepository::new(&db);

        let a = Character::new("a".to_string(), "A".to_string());
        let b = Character::new("b".to_string(), "B".to_string());
        repo.create_character(&a).unwrap();
        repo.create_character(&b).unwrap();

        repo.create_phase(&CharacterPhase::new(a.id, "p1".to_string(), "One".to_string(), 0))
            .unwrap();
        // Same key, different character: fine.
        repo.create_phase(&CharacterPhase::new(b.id, "p1".to_string(), "One".to_string(), 0))
            .unwrap();
        // Same key, same character: rejected by the schema.
        let clash = repo.create_phase(&CharacterPhase::new(a.id, "p1".to_string(), "Dup".to_string(), 1));
        assert!(clash.is_err());
    }

    #[test]
    fn test_alias_resolution_prefers_project_scope() {
        let db = Database::in_memory().unwrap();
        let repo = CharacterRepository::new(&db);

        let project_id = insert_test_project(&db);
        let other_project_id = insert_test_project(&db);

        let global_char = Character::new("voice".to_string(), "Voice".to_string());
        let local_char = Character::new("miyako".to_string(), "Miyako".to_string());
        repo.create_character(&global_char).unwrap();
        repo.create_character(&local_char).unwrap();

        // A global alias (project_id NULL) applies in every project...
        repo.add_alias(&CharacterAlias::new(global_char.id, None, "Miyako".to_string()))
            .unwrap();
        // ...until this project overrides it.
        repo.add_alias(&CharacterAlias::new(
            local_char.id,
            Some(project_id),
            "  MIYAKO  ".to_string(),
        ))
        .unwrap();

        // Normalization happens on both sides, so casing and padding are irrelevant.
        let resolved = repo.resolve_speaker(&project_id, "miyako").unwrap().unwrap();
        assert_eq!(resolved.id, local_char.id);
        let resolved = repo.resolve_speaker(&project_id, "  Miyako ").unwrap().unwrap();
        assert_eq!(resolved.id, local_char.id);

        // Another project only sees the global alias.
        let resolved = repo.resolve_speaker(&other_project_id, "Miyako").unwrap().unwrap();
        assert_eq!(resolved.id, global_char.id);

        // An unknown tag resolves to nothing rather than to a guess.
        assert!(repo.resolve_speaker(&project_id, "???").unwrap().is_none());
        assert!(repo.resolve_speaker(&project_id, "   ").unwrap().is_none());

        // Both aliases are visible in the project.
        assert_eq!(repo.list_aliases_for_project(&project_id).unwrap().len(), 2);
        assert_eq!(repo.list_aliases(&local_char.id).unwrap().len(), 1);
    }

    #[test]
    fn test_alias_uniqueness_is_structural() {
        let db = Database::in_memory().unwrap();
        let repo = CharacterRepository::new(&db);

        let a = Character::new("a".to_string(), "A".to_string());
        let b = Character::new("b".to_string(), "B".to_string());
        repo.create_character(&a).unwrap();
        repo.create_character(&b).unwrap();

        repo.add_alias(&CharacterAlias::new(a.id, None, "Miyako".to_string()))
            .unwrap();
        // One tag, at most one character — enforced by the unique index, not by code.
        let clash = repo.add_alias(&CharacterAlias::new(b.id, None, "miyako".to_string()));
        assert!(clash.is_err());
    }

    #[test]
    fn test_project_character_links() {
        let db = Database::in_memory().unwrap();
        let repo = CharacterRepository::new(&db);

        let project_id = insert_test_project(&db);
        let character = Character::new("miyako".to_string(), "Miyako".to_string());
        repo.create_character(&character).unwrap();
        let phase = CharacterPhase::new(character.id, "p1".to_string(), "Act 1".to_string(), 0);
        repo.create_phase(&phase).unwrap();

        repo.link_character_to_project(&project_id, &character.id, None).unwrap();
        let link = repo.get_project_character(&project_id, &character.id).unwrap().unwrap();
        assert!(link.default_phase_id.is_none());

        // Re-linking updates rather than failing.
        repo.link_character_to_project(&project_id, &character.id, Some(&phase.id)).unwrap();
        let link = repo.get_project_character(&project_id, &character.id).unwrap().unwrap();
        assert_eq!(link.default_phase_id, Some(phase.id));

        assert_eq!(repo.list_characters_for_project(&project_id).unwrap().len(), 1);
        assert_eq!(repo.list_project_characters(&project_id).unwrap().len(), 1);

        repo.unlink_character_from_project(&project_id, &character.id).unwrap();
        assert!(repo.list_characters_for_project(&project_id).unwrap().is_empty());
        // The character itself is library-global and survives.
        assert!(repo.get_character(&character.id).unwrap().is_some());
    }
}
