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
//! - **Into the card store** — [`crate::services::cards::migrate_file_cards`]
//!   brings each file in as a character card of the project (the cards of the
//!   Characters view), once, the first time the project's cards are read.
//!
//! # What is left here
//!
//! Only the types the file format is made of. The manager that read and wrote
//! the directory is gone: nothing reads the files as a store any more, and
//! the two readers that remain (the ingest and the migration) use the lenient
//! reader in `services::character`, because cards written by older builds
//! exist with `exampleSegmentIds` serialised as the string `"[]"`, which
//! [`CharacterCard`] cannot deserialise.
//!
//! Ids here are 8-hex-char short ids; the database uses UUIDs. The two are
//! bridged by a recorded legacy id, never by reinterpreting one as the other.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};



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
