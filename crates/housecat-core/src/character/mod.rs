//! Legacy file-based character cards: **import and export format only**.
//!
//! Reads and writes character cards as JSON files under the project's
//! `.housecat/characters/` directory, laid out as
//! `.housecat/characters/{group-slug}/{name-shortid}.json`, where the short id
//! is the first 8 hex characters of a UUID.
//!
//! # Status
//!
//! This is no longer the authoritative store. Since schema v5 the database owns
//! characters: `characters`, `character_phases`, `character_aliases` and
//! `project_characters`, orchestrated by [`crate::services::character`] over
//! [`crate::db::CharacterRepository`]. Voice-scoped matching has to join
//! segment → phase → character in SQL on the editor's hot path,
//! `segments.speaker_id` needs referential integrity, and the Master TM is
//! cross-project so voice scope must outlive any one project's files — none of
//! which a directory of JSON files can provide. See locked decision 1 of
//! `MILESTONE-B-PLAN.md`.
//!
//! What survives here is the thing the file layer was actually good at: being a
//! plain-text, diffable, committable representation. The directory is now a
//! materialised view:
//!
//! - **In** — [`crate::services::character::ingest_legacy_cards`] copies every
//!   card in the tree into the database once per project, recording each card's
//!   short id in `character_phases.legacy_file_id`. It copies and never
//!   deletes; the files below stay exactly as they are.
//! - **Out** — [`crate::services::character::export_characters_to_files`]
//!   regenerates the tree from the database on demand, putting an ingested card
//!   back at the path it came from.
//!
//! # Compatibility notes
//!
//! [`CharacterCardManager`] is still the code path every current caller uses,
//! and its behaviour is deliberately unchanged; repointing those callers at the
//! database service is a separate step. Two things are worth knowing before
//! relying on it:
//!
//! - Cards written by older builds exist in the wild with `exampleSegmentIds`
//!   serialised as the string `"[]"` rather than as an array. [`CharacterCard`]
//!   cannot deserialise those, and [`CharacterCardManager::list_cards`] skips
//!   unparseable files silently. The ingest in `services::character` therefore
//!   reads the files with its own lenient reader rather than through this
//!   manager.
//! - Ids here are 8-hex-char short ids; the database uses UUIDs. The two are
//!   bridged by `legacy_file_id`, never by reinterpreting one as the other.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Short ID length (first 8 chars of UUID)
const SHORT_ID_LEN: usize = 8;

// ============================================================
// Types
// ============================================================

/// Voice profile for a character
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterVoiceProfile {
    pub formality: String,
    pub speech_patterns: String,
    pub pronouns: String,
    pub sentence_endings: String,
    pub notes: String,
}

impl Default for CharacterVoiceProfile {
    fn default() -> Self {
        Self {
            formality: "neutral".to_string(),
            speech_patterns: String::new(),
            pronouns: String::new(),
            sentence_endings: String::new(),
            notes: String::new(),
        }
    }
}

/// A character card stored as a JSON file
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterCard {
    pub id: String,
    pub name: String,
    pub group: Option<String>,
    pub voice_profile: CharacterVoiceProfile,
    pub vocabulary_notes: String,
    #[serde(default)]
    pub example_segment_ids: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl CharacterCard {
    pub fn new(name: String, group: Option<String>) -> Self {
        let now = Utc::now();
        let id = generate_short_id();
        Self {
            id,
            name,
            group,
            voice_profile: CharacterVoiceProfile::default(),
            vocabulary_notes: String::new(),
            example_segment_ids: Vec::new(),
            created_at: now,
            updated_at: now,
        }
    }

    /// Generate the filename for this card
    pub fn filename(&self) -> String {
        format!("{}-{}.json", slugify(&self.name), &self.id)
    }
}

/// A character card group (represented by a directory)
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterGroup {
    pub id: String,
    pub name: String,
    pub description: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl CharacterGroup {
    pub fn new(name: String, description: String) -> Self {
        let now = Utc::now();
        Self {
            id: generate_short_id(),
            name,
            description,
            created_at: now,
            updated_at: now,
        }
    }

    /// Get the directory name for this group
    pub fn dirname(&self) -> String {
        format!("{}-{}", slugify(&self.name), &self.id)
    }
}

/// Group metadata stored in _group.json within each group directory
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GroupMetadata {
    pub id: String,
    pub name: String,
    pub description: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

// ============================================================
// Character Card Manager
// ============================================================

/// Manages character cards stored in the file system
pub struct CharacterCardManager {
    base_path: PathBuf,
}

impl CharacterCardManager {
    /// Create a new manager for a project
    pub fn new(project_path: &Path) -> Self {
        let base_path = project_path.join(".housecat").join("characters");
        Self { base_path }
    }

    /// Ensure the characters directory exists
    pub fn ensure_dir(&self) -> Result<(), String> {
        fs::create_dir_all(&self.base_path)
            .map_err(|e| format!("Failed to create characters directory: {}", e))
    }

    // =========================================================
    // Group Operations
    // =========================================================

    /// List all character groups
    pub fn list_groups(&self) -> Result<Vec<CharacterGroup>, String> {
        self.ensure_dir()?;

        let mut groups = Vec::new();

        let entries = fs::read_dir(&self.base_path)
            .map_err(|e| format!("Failed to read characters directory: {}", e))?;

        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let metadata_path = path.join("_group.json");
                if metadata_path.exists() {
                    if let Ok(content) = fs::read_to_string(&metadata_path) {
                        if let Ok(meta) = serde_json::from_str::<GroupMetadata>(&content) {
                            groups.push(CharacterGroup {
                                id: meta.id,
                                name: meta.name,
                                description: meta.description,
                                created_at: meta.created_at,
                                updated_at: meta.updated_at,
                            });
                        }
                    }
                }
            }
        }

        groups.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(groups)
    }

    /// Create a new group
    pub fn create_group(&self, name: String, description: String) -> Result<CharacterGroup, String> {
        self.ensure_dir()?;

        let group = CharacterGroup::new(name, description);
        let group_dir = self.base_path.join(group.dirname());

        fs::create_dir_all(&group_dir)
            .map_err(|e| format!("Failed to create group directory: {}", e))?;

        let metadata = GroupMetadata {
            id: group.id.clone(),
            name: group.name.clone(),
            description: group.description.clone(),
            created_at: group.created_at,
            updated_at: group.updated_at,
        };

        let metadata_path = group_dir.join("_group.json");
        let content = serde_json::to_string_pretty(&metadata)
            .map_err(|e| format!("Failed to serialize group metadata: {}", e))?;

        fs::write(&metadata_path, content)
            .map_err(|e| format!("Failed to write group metadata: {}", e))?;

        Ok(group)
    }

    /// Update a group
    pub fn update_group(&self, id: &str, name: String, description: String) -> Result<(), String> {
        let group_dir = self.find_group_dir(id)?
            .ok_or_else(|| format!("Group not found: {}", id))?;

        let metadata_path = group_dir.join("_group.json");
        let content = fs::read_to_string(&metadata_path)
            .map_err(|e| format!("Failed to read group metadata: {}", e))?;

        let mut meta: GroupMetadata = serde_json::from_str(&content)
            .map_err(|e| format!("Failed to parse group metadata: {}", e))?;

        meta.name = name;
        meta.description = description;
        meta.updated_at = Utc::now();

        let new_content = serde_json::to_string_pretty(&meta)
            .map_err(|e| format!("Failed to serialize group metadata: {}", e))?;

        fs::write(&metadata_path, new_content)
            .map_err(|e| format!("Failed to write group metadata: {}", e))?;

        Ok(())
    }

    /// Delete a group and all its cards
    pub fn delete_group(&self, id: &str) -> Result<(), String> {
        let group_dir = self.find_group_dir(id)?
            .ok_or_else(|| format!("Group not found: {}", id))?;

        fs::remove_dir_all(&group_dir)
            .map_err(|e| format!("Failed to delete group directory: {}", e))?;

        Ok(())
    }

    /// Find a group directory by ID
    fn find_group_dir(&self, id: &str) -> Result<Option<PathBuf>, String> {
        if !self.base_path.exists() {
            return Ok(None);
        }

        let entries = fs::read_dir(&self.base_path)
            .map_err(|e| format!("Failed to read characters directory: {}", e))?;

        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let dirname = path.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("");
                if dirname.ends_with(&format!("-{}", id)) {
                    return Ok(Some(path));
                }
            }
        }

        Ok(None)
    }

    // =========================================================
    // Card Operations
    // =========================================================

    /// List all character cards, optionally filtered by group
    pub fn list_cards(&self, group_id: Option<&str>) -> Result<Vec<CharacterCard>, String> {
        self.ensure_dir()?;

        let mut cards = Vec::new();

        match group_id {
            Some(gid) => {
                if let Some(group_dir) = self.find_group_dir(gid)? {
                    cards.extend(self.read_cards_from_dir(&group_dir)?);
                }
            }
            None => {
                // Read cards from all groups
                let entries = fs::read_dir(&self.base_path)
                    .map_err(|e| format!("Failed to read characters directory: {}", e))?;

                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        cards.extend(self.read_cards_from_dir(&path)?);
                    }
                }

                // Also read ungrouped cards from base directory
                cards.extend(self.read_cards_from_dir(&self.base_path)?);
            }
        }

        cards.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(cards)
    }

    /// Read all character cards from a directory
    fn read_cards_from_dir(&self, dir: &Path) -> Result<Vec<CharacterCard>, String> {
        let mut cards = Vec::new();

        let entries = fs::read_dir(dir)
            .map_err(|e| format!("Failed to read directory: {}", e))?;

        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                let filename = path.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("");

                // Skip metadata files
                if filename.starts_with('_') {
                    continue;
                }

                if filename.ends_with(".json") {
                    if let Ok(content) = fs::read_to_string(&path) {
                        if let Ok(card) = serde_json::from_str::<CharacterCard>(&content) {
                            cards.push(card);
                        }
                    }
                }
            }
        }

        Ok(cards)
    }

    /// Get a single card by ID
    pub fn get_card(&self, id: &str) -> Result<Option<CharacterCard>, String> {
        let cards = self.list_cards(None)?;
        Ok(cards.into_iter().find(|c| c.id == id))
    }

    /// Create a new character card
    pub fn create_card(
        &self,
        group_id: Option<&str>,
        name: String,
        voice_profile: CharacterVoiceProfile,
        vocabulary_notes: String,
        example_segment_ids: Vec<String>,
    ) -> Result<CharacterCard, String> {
        self.ensure_dir()?;

        // Determine group name for the card
        let group_name = if let Some(gid) = group_id {
            let groups = self.list_groups()?;
            groups.into_iter()
                .find(|g| g.id == gid)
                .map(|g| g.name)
        } else {
            None
        };

        let mut card = CharacterCard::new(name, group_name.clone());
        card.voice_profile = voice_profile;
        card.vocabulary_notes = vocabulary_notes;
        card.example_segment_ids = example_segment_ids;

        // Determine target directory
        let target_dir = if let Some(gid) = group_id {
            self.find_group_dir(gid)?
                .ok_or_else(|| format!("Group not found: {}", gid))?
        } else {
            self.base_path.clone()
        };

        let file_path = target_dir.join(card.filename());
        let content = serde_json::to_string_pretty(&card)
            .map_err(|e| format!("Failed to serialize card: {}", e))?;

        fs::write(&file_path, content)
            .map_err(|e| format!("Failed to write card file: {}", e))?;

        Ok(card)
    }

    /// Update an existing character card
    pub fn update_card(
        &self,
        id: &str,
        group_id: Option<&str>,
        name: String,
        voice_profile: CharacterVoiceProfile,
        vocabulary_notes: String,
        example_segment_ids: Vec<String>,
    ) -> Result<(), String> {
        // Find and delete the old card file
        let old_path = self.find_card_file(id)?
            .ok_or_else(|| format!("Card not found: {}", id))?;

        let old_content = fs::read_to_string(&old_path)
            .map_err(|e| format!("Failed to read card: {}", e))?;

        let mut card: CharacterCard = serde_json::from_str(&old_content)
            .map_err(|e| format!("Failed to parse card: {}", e))?;

        // Update fields
        card.name = name;
        card.voice_profile = voice_profile;
        card.vocabulary_notes = vocabulary_notes;
        card.example_segment_ids = example_segment_ids;
        card.updated_at = Utc::now();

        // Update group if specified
        if let Some(gid) = group_id {
            let groups = self.list_groups()?;
            card.group = groups.into_iter()
                .find(|g| g.id == gid)
                .map(|g| g.name);
        }

        // Delete old file
        fs::remove_file(&old_path)
            .map_err(|e| format!("Failed to delete old card file: {}", e))?;

        // Determine target directory
        let target_dir = if let Some(gid) = group_id {
            self.find_group_dir(gid)?
                .ok_or_else(|| format!("Group not found: {}", gid))?
        } else {
            self.base_path.clone()
        };

        // Write new file
        let new_path = target_dir.join(card.filename());
        let content = serde_json::to_string_pretty(&card)
            .map_err(|e| format!("Failed to serialize card: {}", e))?;

        fs::write(&new_path, content)
            .map_err(|e| format!("Failed to write card file: {}", e))?;

        Ok(())
    }

    /// Delete a character card
    pub fn delete_card(&self, id: &str) -> Result<(), String> {
        let path = self.find_card_file(id)?
            .ok_or_else(|| format!("Card not found: {}", id))?;

        fs::remove_file(&path)
            .map_err(|e| format!("Failed to delete card file: {}", e))?;

        Ok(())
    }

    /// Find a card file by ID
    fn find_card_file(&self, id: &str) -> Result<Option<PathBuf>, String> {
        if !self.base_path.exists() {
            return Ok(None);
        }

        // Search in base directory
        if let Some(path) = self.find_card_in_dir(&self.base_path, id)? {
            return Ok(Some(path));
        }

        // Search in all group directories
        let entries = fs::read_dir(&self.base_path)
            .map_err(|e| format!("Failed to read characters directory: {}", e))?;

        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if let Some(card_path) = self.find_card_in_dir(&path, id)? {
                    return Ok(Some(card_path));
                }
            }
        }

        Ok(None)
    }

    /// Find a card file in a specific directory
    fn find_card_in_dir(&self, dir: &Path, id: &str) -> Result<Option<PathBuf>, String> {
        let entries = fs::read_dir(dir)
            .map_err(|e| format!("Failed to read directory: {}", e))?;

        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                let filename = path.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("");

                if filename.ends_with(&format!("-{}.json", id)) {
                    return Ok(Some(path));
                }
            }
        }

        Ok(None)
    }

    // =========================================================
    // Import/Export
    // =========================================================

    /// Import a card from another project
    pub fn import_card(&self, card: &CharacterCard, group_id: Option<&str>) -> Result<CharacterCard, String> {
        self.create_card(
            group_id,
            card.name.clone(),
            card.voice_profile.clone(),
            card.vocabulary_notes.clone(),
            card.example_segment_ids.clone(),
        )
    }

    /// Export a card (returns a copy that can be imported elsewhere)
    pub fn export_card(&self, id: &str) -> Result<CharacterCard, String> {
        self.get_card(id)?
            .ok_or_else(|| format!("Card not found: {}", id))
    }
}

// ============================================================
// Utility Functions
// ============================================================

/// Generate a short ID (8 chars from UUID)
fn generate_short_id() -> String {
    uuid::Uuid::new_v4().to_string()[..SHORT_ID_LEN].to_string()
}

/// Convert a string to a URL-safe slug
fn slugify(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_slugify() {
        assert_eq!(slugify("Hello World"), "hello-world");
        assert_eq!(slugify("Test  Multiple   Spaces"), "test-multiple-spaces");
        assert_eq!(slugify("Special@#$Chars!"), "special-chars");
    }

    #[test]
    fn test_character_card_lifecycle() {
        let temp_dir = TempDir::new().unwrap();
        let manager = CharacterCardManager::new(temp_dir.path());

        // Create a group
        let group = manager.create_group(
            "Test Group".to_string(),
            "A test group".to_string(),
        ).unwrap();

        // List groups
        let groups = manager.list_groups().unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, "Test Group");

        // Create a card in the group
        let card = manager.create_card(
            Some(&group.id),
            "Test Character".to_string(),
            CharacterVoiceProfile {
                formality: "formal".to_string(),
                speech_patterns: "Uses archaic language".to_string(),
                pronouns: "she/her".to_string(),
                sentence_endings: "Often ends with ...".to_string(),
                notes: "A noble character".to_string(),
            },
            "Avoid modern slang".to_string(),
            vec![],
        ).unwrap();

        // List cards
        let cards = manager.list_cards(None).unwrap();
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].name, "Test Character");

        // Get card by ID
        let loaded = manager.get_card(&card.id).unwrap().unwrap();
        assert_eq!(loaded.name, "Test Character");
        assert_eq!(loaded.voice_profile.formality, "formal");

        // Update card
        manager.update_card(
            &card.id,
            Some(&group.id),
            "Updated Character".to_string(),
            CharacterVoiceProfile {
                formality: "informal".to_string(),
                ..loaded.voice_profile
            },
            "Updated notes".to_string(),
            vec!["seg1".to_string()],
        ).unwrap();

        let updated = manager.get_card(&card.id).unwrap().unwrap();
        assert_eq!(updated.name, "Updated Character");
        assert_eq!(updated.voice_profile.formality, "informal");

        // Delete card
        manager.delete_card(&card.id).unwrap();
        let deleted = manager.get_card(&card.id).unwrap();
        assert!(deleted.is_none());

        // Delete group
        manager.delete_group(&group.id).unwrap();
        let groups = manager.list_groups().unwrap();
        assert!(groups.is_empty());
    }
}
