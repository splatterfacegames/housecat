//! Character cards: import, save with a note, revisions, compare, export.
//!
//! This is the one implementation behind the Tauri commands, the registry
//! actions (`services::actions::cards`) and the Slint Characters view. It
//! sits on the card model (`models::character_card`, `CharacterCardRepository`),
//! not on the narrative-character model in `services::character`.
//!
//! # What an export keeps
//!
//! The card model stores a card as parsed fields plus the keys HouseCat does
//! not know (`extensions`, `extra`). That keeps every *value* but not the
//! *bytes* another tool wrote: key order, indentation, escapes, and anything
//! at the top level of a V2/V3 file outside `data`. So a JSON import also
//! records the file's text, in the card itself under
//! `extensions.housecat.import` (the SillyTavern spec reserves `extensions`
//! for an application's own data). That record never leaves HouseCat: every
//! export strips it.
//!
//! [`ExportMode::AsImported`] then writes, for a JSON export:
//!
//! * the recorded text, byte for byte, when no field differs from the import;
//! * the recorded text with only the changed values replaced in place
//!   (`parser::json_splice`) when the card was edited;
//! * HouseCat's own V2 layout when there is no recorded text (a card made
//!   here, or imported from a PNG) or the edit cannot be made in place.
//!
//! For a PNG export the image is the card's avatar file. When that file
//! already holds exactly this card it is copied byte for byte; otherwise the
//! card chunks are rewritten and every other chunk is copied through
//! (`parser::embed_card_in_png`).

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{json, Map, Value};
use uuid::Uuid;

use crate::db::archive_store::sha256_hex;
use crate::db::{CharacterCardRepository, Database, DbError, ProjectRepository};
use crate::models::{CharacterCard, CharacterCardData, CharacterCardRevision, StaleSegment};
use crate::parser::json_splice::{self, Splice};
use crate::parser::{
    embed_card_in_png, extract_card_from_png, is_png, parse_card_json, to_card_json, CardError,
    CardSpec,
};

/// The key under `extensions` that holds HouseCat's own record of a card.
pub const HOUSECAT_EXTENSION: &str = "housecat";

/// A source text larger than this is not recorded; such a card is exported
/// in HouseCat's layout.
const MAX_RECORDED_SOURCE: usize = 4 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum CardServiceError {
    #[error("There is no project {0}")]
    ProjectNotFound(Uuid),
    #[error("There is no character card {0}")]
    CardNotFound(Uuid),
    #[error("That character card is not available in the active project")]
    NotInProject,
    #[error("A character card needs a name")]
    NoName,
    #[error("Could not read {path:?}: {source}")]
    Read { path: PathBuf, source: std::io::Error },
    #[error("Could not write {path:?}: {source}")]
    Write { path: PathBuf, source: std::io::Error },
    #[error("Card files must be UTF-8 JSON or a PNG card")]
    NotUtf8,
    #[error("{0}")]
    Card(#[from] CardError),
    #[error("This card has no avatar image, so it can only be exported as JSON")]
    NoAvatar,
    #[error("Could not read the avatar at {path}: {source}")]
    AvatarUnreadable { path: String, source: std::io::Error },
    #[error("The avatar at {0} is not a PNG, so the card can only be exported as JSON")]
    AvatarNotPng(String),
    #[error("Card {card} has no revision {revision}")]
    RevisionNotFound { card: Uuid, revision: u32 },
    #[error(transparent)]
    Database(#[from] DbError),
}

pub type Result<T> = std::result::Result<T, CardServiceError>;

// ============================================================
// The import record
// ============================================================

/// How a card came into HouseCat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportRecord {
    /// `json` or `png`.
    pub format: String,
    /// SHA-256 of the imported file.
    pub sha256: String,
    /// The file's text, for a JSON import small enough to keep.
    #[serde(skip_serializing)]
    pub text: Option<String>,
}

/// The record a card carries, if it was imported.
pub fn import_record(data: &CharacterCardData) -> Option<ImportRecord> {
    let record = data.extensions.get(HOUSECAT_EXTENSION)?.get("import")?;
    Some(ImportRecord {
        format: record.get("format")?.as_str()?.to_string(),
        sha256: record.get("sha256")?.as_str()?.to_string(),
        text: record.get("text").and_then(Value::as_str).map(str::to_string),
    })
}

fn with_import_record(mut data: CharacterCardData, format: &str, sha256: &str, text: Option<&str>) -> CharacterCardData {
    let mut record = Map::new();
    record.insert("format".into(), json!(format));
    record.insert("sha256".into(), json!(sha256));
    if let Some(text) = text.filter(|text| text.len() <= MAX_RECORDED_SOURCE) {
        record.insert("text".into(), json!(text));
    }
    data.extensions.insert(HOUSECAT_EXTENSION.into(), json!({ "import": record }));
    data
}

/// The card as another tool should see it: without HouseCat's own record.
pub fn portable(data: &CharacterCardData) -> CharacterCardData {
    let mut data = data.clone();
    data.extensions.remove(HOUSECAT_EXTENSION);
    data
}

/// A card's fields as a JSON object, without HouseCat's own record. Two
/// cards are the same card when these are equal.
pub fn portable_fields(data: &CharacterCardData) -> Map<String, Value> {
    match serde_json::to_value(portable(data)) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

fn parse_text(text: &str) -> std::result::Result<CharacterCardData, CardError> {
    // serde_json refuses a byte order mark; the recorded text keeps it.
    parse_card_json(text.strip_prefix('\u{feff}').unwrap_or(text))
}

/// What a card holds that HouseCat does not use and writes back untouched,
/// as short labels: `extensions.depth_prompt`, `character_book (12 entries)`,
/// `2 unknown keys`.
pub fn kept_as_imported(data: &CharacterCardData) -> Vec<String> {
    let mut kept: Vec<String> = data
        .extensions
        .keys()
        .filter(|key| key.as_str() != HOUSECAT_EXTENSION)
        .map(|key| format!("extensions.{key}"))
        .collect();
    if let Some(book) = data.extra.get("character_book") {
        let entries = book.get("entries").and_then(Value::as_array).map_or(0, Vec::len);
        kept.push(format!("character_book ({entries} {})", if entries == 1 { "entry" } else { "entries" }));
    }
    // A card HouseCat wrote carries `spec` and `spec_version` inside `data`
    // as well (`to_card_json`); they are the format's label, not content.
    let unknown = data
        .extra
        .keys()
        .filter(|key| !matches!(key.as_str(), "character_book" | "spec" | "spec_version"))
        .count();
    if unknown > 0 {
        kept.push(format!("{unknown} unknown {}", if unknown == 1 { "key" } else { "keys" }));
    }
    kept
}

// ============================================================
// Reading
// ============================================================

fn require_project(db: &Database, project_id: &Uuid) -> Result<()> {
    ProjectRepository::new(db)
        .get_project(project_id)?
        .map(|_| ())
        .ok_or(CardServiceError::ProjectNotFound(*project_id))
}

/// The cards a project owns or was given, by name.
///
/// The first time a project's cards are read, card files left in its folder
/// by older builds are brought into the database ([`migrate_file_cards`]), so
/// that every front end shows the same characters.
pub fn list_cards(db: &Database, project_id: &Uuid) -> Result<Vec<CharacterCard>> {
    require_project(db, project_id)?;
    ensure_file_cards_migrated(db, project_id)?;
    Ok(CharacterCardRepository::new(db).list_cards(project_id)?)
}

// ============================================================
// Cards that were files
// ============================================================
//
// Older builds kept character cards as JSON files under the project folder
// (`.housecat/characters/{group}/{name}-{shortid}.json`); the headless
// `character` subcommands and the `character_list` / `character_get` tools
// read and wrote those files while the app used the database, so an agent and
// the translator saw different characters. The database is the one store
// now. These functions bring the files in, once, and never touch them.

/// Where on a card HouseCat records the file it was migrated from.
const LEGACY_FILE_KEY: &str = "legacy_file";

/// `app_settings` key prefix of a project's migration record.
const FILE_MIGRATION_RECORD: &str = "card_file_migration";

/// One file card and what the migration did, or would do, with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct MigratedFileCard {
    /// The file, as an absolute path.
    pub file: PathBuf,
    /// The card's short id in the file store.
    pub legacy_id: String,
    pub name: String,
    /// The database card: the one created for it, or the one it matched.
    pub card_id: Option<Uuid>,
    /// A card of this project that already had this name when the file was
    /// brought in. A name alone does not say they are the same character, so
    /// the file still becomes its own card; this is here so a person can
    /// compare the two and delete one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub same_name_as: Option<Uuid>,
}

/// What a migration of a project's card files did, or with a preview would do.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct FileCardMigration {
    /// The folder that was read: `<project>/.housecat/characters`.
    pub folder: PathBuf,
    /// Card files found.
    pub found: usize,
    /// Files that became a new database card.
    pub imported: Vec<MigratedFileCard>,
    /// Files whose card the database already holds: one that records this
    /// file's short id (it was migrated before). A card with the same name
    /// does not count: see [`MigratedFileCard::same_name_as`].
    pub already_present: Vec<MigratedFileCard>,
    /// Files that could not be read, with the reason. They are reported, not
    /// fatal, and are tried again by the next explicit migration.
    pub unreadable: Vec<(PathBuf, String)>,
}

/// The short id of the file a card was migrated from, if it was.
pub fn legacy_file_id(data: &CharacterCardData) -> Option<&str> {
    data.extensions.get(HOUSECAT_EXTENSION)?.get(LEGACY_FILE_KEY)?.get("id")?.as_str()
}

fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// The file store's voice profile as the two card fields that hold it:
/// `personality` (formality, speech patterns, pronouns, sentence endings, one
/// labelled line each) and `creator_notes` (the notes, then the vocabulary
/// notes). Used by the migration and by `character create-card`, so a card
/// made either way reads the same.
pub fn voice_profile_fields(
    formality: &str,
    speech_patterns: &str,
    pronouns: &str,
    sentence_endings: &str,
    notes: &str,
    vocabulary_notes: &str,
) -> (String, String) {
    let mut voice = Vec::new();
    for (label, value) in [
        ("Formality", formality),
        ("Speech patterns", speech_patterns),
        ("Pronouns", pronouns),
        ("Sentence endings", sentence_endings),
    ] {
        // "default" is the file store's word for "not set".
        if !value.trim().is_empty() && !(label == "Formality" && value.trim() == "default") {
            voice.push(format!("{label}: {}", value.trim()));
        }
    }
    let mut kept = Vec::new();
    if !notes.trim().is_empty() {
        kept.push(notes.trim().to_string());
    }
    if !vocabulary_notes.trim().is_empty() {
        kept.push(format!("Vocabulary: {}", vocabulary_notes.trim()));
    }
    (voice.join("\n"), kept.join("\n\n"))
}

/// Delete a card this project owns, with its revisions and links.
pub fn delete_card(db: &Database, project_id: &Uuid, card_id: &Uuid) -> Result<()> {
    Ok(CharacterCardRepository::new(db).delete_card_globally(project_id, card_id)?)
}

/// Copy a card into `project_id` as a new card of that project, optionally
/// filed under `group` (its first tag). The source card is not changed.
pub fn copy_card(db: &Database, project_id: &Uuid, source: &CharacterCard, group: Option<&str>) -> Result<CharacterCard> {
    require_project(db, project_id)?;
    let mut card = CharacterCard::new(*project_id, source.data.name.clone());
    card.data = source.data.clone();
    // A copy is not the card that was migrated from a file.
    if let Some(Value::Object(own)) = card.data.extensions.get_mut(HOUSECAT_EXTENSION) {
        own.remove(LEGACY_FILE_KEY);
    }
    if let Some(group) = group.map(str::trim).filter(|group| !group.is_empty()) {
        card.data.tags.retain(|tag| tag != group);
        card.data.tags.insert(0, group.to_string());
    }
    card.avatar_path.clone_from(&source.avatar_path);
    CharacterCardRepository::new(db).create_card(&card)?;
    Ok(card)
}

/// A file card as a database card. Every value of the file is kept verbatim
/// under `extensions.housecat.legacy_file` (which no export writes); the
/// fields a person reads are filled from it so the card is useful as it is.
fn card_data_from_file(card: &crate::services::character::LegacyFileCard) -> CharacterCardData {
    let (personality, creator_notes) = voice_profile_fields(
        &card.formality,
        &card.speech_patterns,
        &card.pronouns,
        &card.sentence_endings,
        &card.notes,
        &card.vocabulary_notes,
    );
    let mut data = CharacterCardData {
        name: card.name.clone(),
        personality,
        creator_notes,
        tags: card.group.iter().cloned().collect(),
        ..CharacterCardData::default()
    };
    data.extensions.insert(
        HOUSECAT_EXTENSION.into(),
        json!({ LEGACY_FILE_KEY: {
            "id": card.id,
            "group": card.group,
            "voice_profile": {
                "formality": card.formality,
                "speech_patterns": card.speech_patterns,
                "pronouns": card.pronouns,
                "sentence_endings": card.sentence_endings,
                "notes": card.notes,
            },
            "vocabulary_notes": card.vocabulary_notes,
            "example_segment_ids": card.example_segment_ids,
        }}),
    );
    data
}

fn migration_record_key(project_id: &Uuid) -> String {
    format!("{FILE_MIGRATION_RECORD}:{project_id}")
}

/// What the last migration of this project's card files recorded, if one has
/// run.
pub fn file_card_migration_record(db: &Database, project_id: &Uuid) -> Result<Option<FileCardMigration>> {
    use rusqlite::OptionalExtension;
    let conn = db.get()?;
    let raw: Option<String> = conn
        .query_row("SELECT value FROM app_settings WHERE key = ?", [migration_record_key(project_id)], |row| {
            row.get(0)
        })
        .optional()
        .map_err(crate::db::DbError::from)?;
    Ok(raw.and_then(|raw| serde_json::from_str(&raw).ok()))
}

/// Bring the card files in a project's folder into the database.
///
/// * **Nothing on disk is deleted or changed.** The files are read.
/// * **Safe to repeat.** A file is already in the database when a card of
///   this project records the file's short id (it was migrated before); such
///   a file is listed under `already_present` and nothing is written for it.
///   A card that merely has the same name (compared without case or
///   surrounding space) is not taken to be the same character: the file still
///   becomes a card, and the entry names the other one in `same_name_as`.
/// * **What it did is recorded** under `card_file_migration:<project id>` in
///   `app_settings`: every file, and the card it became or matched.
///
/// With [`Store::Preview`] the files are read and matched and nothing is
/// written, not even the record.
pub fn migrate_file_cards(db: &Database, project_id: &Uuid, store: Store) -> Result<FileCardMigration> {
    let project = ProjectRepository::new(db)
        .get_project(project_id)?
        .ok_or(CardServiceError::ProjectNotFound(*project_id))?;
    let folder = project.path.join(".housecat").join("characters");
    let (files, unreadable) = crate::services::character::read_legacy_file_cards(&project.path)
        .map_err(|error| CardServiceError::Read {
            path: folder.clone(),
            source: std::io::Error::other(error.to_string()),
        })?;
    let repo = CharacterCardRepository::new(db);
    let mut existing: Vec<CharacterCard> =
        repo.list_cards(project_id)?.into_iter().filter(|card| card.project_id == *project_id).collect();

    let mut report = FileCardMigration { folder, found: files.len() + unreadable.len(), unreadable, ..Default::default() };
    for file in files {
        // Only the file's own id identifies its card; a name never does.
        let matched = existing.iter().find(|card| legacy_file_id(&card.data) == Some(file.id.as_str()));
        let mut entry = MigratedFileCard {
            file: file.path.clone(),
            legacy_id: file.id.clone(),
            name: file.name.clone(),
            card_id: matched.map(|card| card.id),
            same_name_as: None,
        };
        if matched.is_some() {
            report.already_present.push(entry);
            continue;
        }
        entry.same_name_as =
            existing.iter().find(|card| same_name(&card.data.name, &file.name)).map(|card| card.id);
        let mut card = CharacterCard::new(*project_id, file.name.clone());
        card.data = card_data_from_file(&file);
        if store == Store::Write {
            repo.create_card(&card)?;
            entry.card_id = Some(card.id);
        }
        // A second file with the same short id in this run is the same card.
        existing.push(card);
        report.imported.push(entry);
    }

    if store == Store::Write {
        let conn = db.get()?;
        conn.execute(
            "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            rusqlite::params![
                migration_record_key(project_id),
                serde_json::to_string(&report).unwrap_or_default()
            ],
        )
        .map_err(crate::db::DbError::from)?;
    }
    Ok(report)
}

/// Run [`migrate_file_cards`] the first time a project's cards are read. A
/// project with no card files in its folder is left entirely alone (nothing
/// is written, so a read stays a read); one that has been migrated is not
/// read again.
fn ensure_file_cards_migrated(db: &Database, project_id: &Uuid) -> Result<()> {
    let Some(project) = ProjectRepository::new(db).get_project(project_id)? else {
        return Ok(());
    };
    if !project.path.join(".housecat").join("characters").is_dir() {
        return Ok(());
    }
    if file_card_migration_record(db, project_id)?.is_some() {
        return Ok(());
    }
    migrate_file_cards(db, project_id, Store::Write)?;
    Ok(())
}

/// The card a caller of the old tools means by `id`: a card's UUID, the short
/// id of the file it was migrated from, or the first eight characters of its
/// UUID (what the file store called a card's id). `None` when nothing, or
/// more than one card, answers to it.
pub fn find_card(db: &Database, project_id: &Uuid, id: &str) -> Result<Option<CharacterCard>> {
    let id = id.trim();
    let cards = list_cards(db, project_id)?;
    if let Ok(uuid) = Uuid::parse_str(id) {
        return Ok(cards.into_iter().find(|card| card.id == uuid));
    }
    if let Some(index) = cards.iter().position(|card| legacy_file_id(&card.data) == Some(id)) {
        return Ok(cards.into_iter().nth(index));
    }
    let lowered = id.to_lowercase();
    let mut by_prefix = cards.into_iter().filter(|card| {
        lowered.len() >= 8 && card.id.to_string().starts_with(&lowered)
    });
    match (by_prefix.next(), by_prefix.next()) {
        (Some(card), None) => Ok(Some(card)),
        _ => Ok(None),
    }
}

pub fn get_card(db: &Database, card_id: &Uuid) -> Result<CharacterCard> {
    CharacterCardRepository::new(db)
        .get_card(card_id)?
        .ok_or(CardServiceError::CardNotFound(*card_id))
}

/// A card's revisions, newest first.
pub fn list_revisions(db: &Database, card_id: &Uuid) -> Result<Vec<CharacterCardRevision>> {
    get_card(db, card_id)?;
    Ok(CharacterCardRepository::new(db).list_revisions(card_id)?)
}

/// One field that differs between two revisions. A side the field is absent
/// from is `null`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FieldDifference {
    pub field: String,
    pub before: Value,
    pub after: Value,
}

/// The fields that differ between two card payloads, in the card's own key
/// order (`before`'s keys first, then keys only `after` has).
pub fn differences(before: &CharacterCardData, after: &CharacterCardData) -> Vec<FieldDifference> {
    let before = portable_fields(before);
    let after = portable_fields(after);
    let mut found = Vec::new();
    for (field, value) in &before {
        let other = after.get(field).cloned().unwrap_or(Value::Null);
        if *value != other {
            found.push(FieldDifference { field: field.clone(), before: value.clone(), after: other });
        }
    }
    for (field, value) in &after {
        if !before.contains_key(field) {
            found.push(FieldDifference { field: field.clone(), before: Value::Null, after: value.clone() });
        }
    }
    found
}

/// The fields that differ between revisions `from` and `to` of a card.
pub fn compare_revisions(db: &Database, card_id: &Uuid, from: u32, to: u32) -> Result<Vec<FieldDifference>> {
    let revisions = list_revisions(db, card_id)?;
    let find = |revision: u32| {
        revisions
            .iter()
            .find(|candidate| candidate.revision == revision)
            .ok_or(CardServiceError::RevisionNotFound { card: *card_id, revision })
    };
    Ok(differences(&find(from)?.data, &find(to)?.data))
}

// ============================================================
// Creating and importing
// ============================================================

/// What a create or an import did.
#[derive(Debug, Clone)]
pub struct CardOutcome {
    pub card: CharacterCard,
    /// False when an existing card was returned instead of a new one.
    pub created: bool,
}

/// Whether to store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Store {
    Write,
    /// Check everything and say what would be stored.
    Preview,
}

/// Create an empty card named `name`.
///
/// With `reuse`, a card of exactly that name that the project already owns
/// is returned instead (the oldest, if there are several), which is what
/// makes a repeated call safe.
pub fn create_card(db: &Database, project_id: &Uuid, name: &str, reuse: bool, store: Store) -> Result<CardOutcome> {
    let name = name.trim();
    if name.is_empty() {
        return Err(CardServiceError::NoName);
    }
    require_project(db, project_id)?;
    let repo = CharacterCardRepository::new(db);
    if reuse {
        let existing = repo
            .list_cards(project_id)?
            .into_iter()
            .filter(|card| card.project_id == *project_id && card.data.name == name)
            .min_by_key(|card| card.created_at);
        if let Some(card) = existing {
            return Ok(CardOutcome { card, created: false });
        }
    }
    let card = CharacterCard::new(*project_id, name.to_string());
    if store == Store::Write {
        repo.create_card(&card)?;
    }
    Ok(CardOutcome { card, created: true })
}

/// A card file as read from disk.
struct ReadCard {
    data: CharacterCardData,
    png: bool,
}

fn read_card_file(path: &Path) -> Result<ReadCard> {
    let bytes = std::fs::read(path).map_err(|source| CardServiceError::Read { path: path.to_path_buf(), source })?;
    let sha256 = sha256_hex(&bytes);
    if is_png(&bytes) {
        let data = extract_card_from_png(&bytes)?;
        return Ok(ReadCard { data: with_import_record(data, "png", &sha256, None), png: true });
    }
    let text = String::from_utf8(bytes).map_err(|_| CardServiceError::NotUtf8)?;
    let data = parse_text(&text)?;
    Ok(ReadCard { data: with_import_record(data, "json", &sha256, Some(&text)), png: false })
}

/// Import a SillyTavern card from a `.json` or `.png` file.
///
/// With `reuse`, a card this project owns that was imported from a file with
/// the same bytes is returned instead of a second copy, whether or not it has
/// been edited since. Without it every import makes a new card, as the
/// desktop app always has.
pub fn import_card(db: &Database, project_id: &Uuid, path: &Path, reuse: bool, store: Store) -> Result<CardOutcome> {
    require_project(db, project_id)?;
    let read = read_card_file(path)?;
    let repo = CharacterCardRepository::new(db);
    if reuse {
        let record = import_record(&read.data);
        let existing = repo
            .list_cards(project_id)?
            .into_iter()
            .filter(|card| card.project_id == *project_id)
            .filter(|card| {
                let theirs = import_record(&card.data);
                theirs.is_some() && theirs.map(|r| r.sha256) == record.as_ref().map(|r| r.sha256.clone())
            })
            .min_by_key(|card| card.created_at);
        if let Some(card) = existing {
            return Ok(CardOutcome { card, created: false });
        }
    }
    let mut card = CharacterCard::new(*project_id, read.data.name.clone());
    card.data = read.data;
    // A PNG card is its own portrait, so the imported file doubles as the avatar.
    if read.png {
        card.avatar_path = Some(path.to_string_lossy().to_string());
    }
    if store == Store::Write {
        repo.create_card(&card)?;
    }
    Ok(CardOutcome { card, created: true })
}

// ============================================================
// Saving
// ============================================================

/// Result of saving a card: the saved card plus how many lines it leaves behind.
///
/// `stale_segment_count` is informational. `None` means the card was saved
/// but the stale-line lookup was unavailable.
#[derive(Debug, Serialize, serde::Deserialize)]
pub struct SaveCardResult {
    pub card: CharacterCard,
    pub stale_segment_count: Option<u32>,
}

fn save_result_with_stale_count<E>(
    card: CharacterCard,
    stale_segments: std::result::Result<Vec<StaleSegment>, E>,
) -> SaveCardResult {
    let stale_segment_count = match stale_segments {
        Ok(segments) => Some(segments.len() as u32),
        Err(_) => {
            log::warn!("character_card_save post_commit derived_stale_segments=unavailable");
            None
        }
    };
    SaveCardResult { card, stale_segment_count }
}

/// Save a card as a new revision, whether or not anything changed, then
/// count the lines that predate it. A failure of that count does not turn a
/// committed save into an error.
pub fn save_card(
    db: &Database,
    project_id: &Uuid,
    card_id: &Uuid,
    data: &CharacterCardData,
    avatar_path: Option<&str>,
    note: Option<&str>,
) -> Result<SaveCardResult> {
    if data.name.trim().is_empty() {
        return Err(CardServiceError::NoName);
    }
    let repo = CharacterCardRepository::new(db);
    let card = repo.save_card_for_project(project_id, card_id, data, avatar_path, note)?;
    let stale_segments = repo.list_stale_segments_for_project(project_id, card_id);
    Ok(save_result_with_stale_count(card, stale_segments))
}

/// The fields of a card a person edits. `None` leaves a field as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CardEdit {
    pub name: Option<String>,
    pub description: Option<String>,
    pub personality: Option<String>,
    pub scenario: Option<String>,
    pub first_mes: Option<String>,
    pub mes_example: Option<String>,
    pub creator_notes: Option<String>,
    pub system_prompt: Option<String>,
    pub post_history_instructions: Option<String>,
    pub creator: Option<String>,
    pub character_version: Option<String>,
    pub tags: Option<Vec<String>>,
}

impl CardEdit {
    /// The text fields, by the name the card format gives each.
    pub const TEXT_FIELDS: [&'static str; 11] = [
        "name",
        "description",
        "personality",
        "scenario",
        "first_mes",
        "mes_example",
        "creator_notes",
        "system_prompt",
        "post_history_instructions",
        "creator",
        "character_version",
    ];

    /// Set the text field called `field`. Returns false for a name that is
    /// not one of [`Self::TEXT_FIELDS`].
    pub fn set_text(&mut self, field: &str, value: String) -> bool {
        let slot = match field {
            "name" => &mut self.name,
            "description" => &mut self.description,
            "personality" => &mut self.personality,
            "scenario" => &mut self.scenario,
            "first_mes" => &mut self.first_mes,
            "mes_example" => &mut self.mes_example,
            "creator_notes" => &mut self.creator_notes,
            "system_prompt" => &mut self.system_prompt,
            "post_history_instructions" => &mut self.post_history_instructions,
            "creator" => &mut self.creator,
            "character_version" => &mut self.character_version,
            _ => return false,
        };
        *slot = Some(value);
        true
    }

    fn apply(&self, data: &mut CharacterCardData) {
        let set = |slot: &mut String, value: &Option<String>| {
            if let Some(value) = value {
                slot.clone_from(value);
            }
        };
        set(&mut data.name, &self.name);
        set(&mut data.description, &self.description);
        set(&mut data.personality, &self.personality);
        set(&mut data.scenario, &self.scenario);
        set(&mut data.first_mes, &self.first_mes);
        set(&mut data.mes_example, &self.mes_example);
        set(&mut data.creator_notes, &self.creator_notes);
        set(&mut data.system_prompt, &self.system_prompt);
        set(&mut data.post_history_instructions, &self.post_history_instructions);
        set(&mut data.creator, &self.creator);
        set(&mut data.character_version, &self.character_version);
        if let Some(tags) = &self.tags {
            data.tags.clone_from(tags);
        }
    }
}

/// What an edit did.
#[derive(Debug, Clone)]
pub struct EditOutcome {
    /// The card as stored now (or as it would be, for a preview).
    pub card: CharacterCard,
    /// The fields the edit changed. Empty means nothing was saved.
    pub changed: Vec<FieldDifference>,
    pub stale_segment_count: Option<u32>,
}

/// Apply `edit` to a card and save it as a new revision with `note`.
///
/// An edit that changes nothing saves nothing: no revision is made and the
/// note is not recorded. Everything the edit does not name, known or not, is
/// kept as it is.
pub fn edit_card(
    db: &Database,
    project_id: Option<&Uuid>,
    card_id: &Uuid,
    edit: &CardEdit,
    note: Option<&str>,
    store: Store,
) -> Result<EditOutcome> {
    let current = get_card(db, card_id)?;
    let project_id = project_id.copied().unwrap_or(current.project_id);
    let visible = CharacterCardRepository::new(db)
        .list_cards(&project_id)?
        .iter()
        .any(|card| card.id == *card_id);
    if !visible {
        return Err(CardServiceError::NotInProject);
    }
    let mut data = current.data.clone();
    edit.apply(&mut data);
    data.name = data.name.trim().to_string();
    if data.name.is_empty() {
        return Err(CardServiceError::NoName);
    }
    let changed = differences(&current.data, &data);
    if changed.is_empty() {
        return Ok(EditOutcome { card: current, changed, stale_segment_count: None });
    }
    if store == Store::Preview {
        let mut card = current;
        card.data = data;
        card.revision += 1;
        return Ok(EditOutcome { card, changed, stale_segment_count: None });
    }
    let saved = save_card(db, &project_id, card_id, &data, current.avatar_path.as_deref(), note)?;
    Ok(EditOutcome { card: saved.card, changed, stale_segment_count: saved.stale_segment_count })
}

// ============================================================
// Exporting
// ============================================================

/// The file format of an export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Json,
    Png,
}

impl ExportFormat {
    /// PNG for a path ending in `.png`, JSON otherwise.
    pub fn for_path(path: &Path) -> Self {
        let png = path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("png"));
        if png { Self::Png } else { Self::Json }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::Png => "png",
        }
    }
}

/// How faithfully to write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportMode {
    /// Keep the imported bytes wherever the card still agrees with them (see
    /// the module documentation).
    AsImported,
    /// Always write HouseCat's own layout with this spec label, as the
    /// desktop app's export always has.
    Rewrite(CardSpec),
}

/// How the bytes of an export relate to what was imported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Fidelity {
    /// The imported file, byte for byte.
    AsImported,
    /// The imported text with only the edited values replaced.
    EditedInPlace,
    /// The image and every other chunk of the avatar PNG as they are, with
    /// the card chunks rewritten.
    ImageKept,
    /// HouseCat's own layout: every value kept, the original bytes not.
    HousecatLayout,
}

/// The bytes of an export, before anything is written.
#[derive(Debug, Clone)]
pub struct Rendered {
    pub bytes: Vec<u8>,
    pub format: ExportFormat,
    pub fidelity: Fidelity,
}

/// The recorded text with the fields that changed since the import replaced
/// in place. `None` when that cannot be done exactly.
fn edited_in_place(source: &str, imported: &Map<String, Value>, current: &Map<String, Value>) -> Option<String> {
    // A key the import had and the card no longer has cannot be spliced out.
    if imported.keys().any(|key| !current.contains_key(key)) {
        return None;
    }
    let root = json_splice::scan_object(source, json_splice::document_start(source))?;
    // A V2/V3 file keeps the card under `data` and may mirror fields beside
    // it for V1 readers; a V1 file is the card itself.
    let envelope = root
        .members_named("data")
        .last()
        .filter(|member| source.as_bytes().get(member.value.start) == Some(&b'{'))
        .and_then(|member| json_splice::scan_object(source, member.value.start));
    let target = envelope.as_ref().unwrap_or(&root);

    let mut splices = Vec::new();
    let mut appended = String::new();
    let (append_at, mut comma) = target.append_at();
    for (key, value) in current {
        if imported.get(key) == Some(value) {
            continue;
        }
        let text = serde_json::to_string(value).ok()?;
        let mut found = false;
        for member in target.members_named(key) {
            splices.push(Splice { range: member.value.clone(), text: text.clone() });
            found = true;
        }
        if !found {
            if comma {
                appended.push(',');
            }
            appended.push_str(&serde_json::to_string(key).ok()?);
            appended.push(':');
            appended.push_str(&text);
            comma = true;
        }
        if envelope.is_some() && key != "data" {
            // A top-level copy that said the same as `data` did follows it.
            for mirror in root.members_named(key) {
                let was: Option<Value> = serde_json::from_str(source.get(mirror.value.clone())?).ok();
                if was.as_ref() == imported.get(key) && was.is_some() {
                    splices.push(Splice { range: mirror.value.clone(), text: text.clone() });
                }
            }
        }
    }
    if !appended.is_empty() {
        splices.push(Splice { range: append_at..append_at, text: appended });
    }
    let out = json_splice::apply(source, splices)?;
    // Never hand out a file that does not read back as this card.
    let reread = parse_text(&out).ok()?;
    (portable_fields(&reread) == *current).then_some(out)
}

fn rewrite_json(data: &CharacterCardData, spec: CardSpec) -> Result<Rendered> {
    Ok(Rendered {
        bytes: to_card_json(data, spec)?.into_bytes(),
        format: ExportFormat::Json,
        fidelity: Fidelity::HousecatLayout,
    })
}

/// The bytes `card` exports as. Reads the avatar file for a PNG; writes nothing.
pub fn render_export(card: &CharacterCard, format: ExportFormat, mode: ExportMode) -> Result<Rendered> {
    let data = portable(&card.data);
    match format {
        ExportFormat::Json => {
            if let ExportMode::Rewrite(spec) = mode {
                return rewrite_json(&data, spec);
            }
            let source = import_record(&card.data).and_then(|record| record.text);
            let Some(source) = source else {
                return rewrite_json(&data, CardSpec::V2);
            };
            let Ok(imported) = parse_text(&source) else {
                return rewrite_json(&data, CardSpec::V2);
            };
            let imported = portable_fields(&imported);
            let current = portable_fields(&data);
            if imported == current {
                return Ok(Rendered { bytes: source.into_bytes(), format, fidelity: Fidelity::AsImported });
            }
            match edited_in_place(&source, &imported, &current) {
                Some(text) => Ok(Rendered { bytes: text.into_bytes(), format, fidelity: Fidelity::EditedInPlace }),
                None => rewrite_json(&data, CardSpec::V2),
            }
        }
        ExportFormat::Png => {
            let avatar = card.avatar_path.as_ref().ok_or(CardServiceError::NoAvatar)?;
            let image = std::fs::read(avatar)
                .map_err(|source| CardServiceError::AvatarUnreadable { path: avatar.clone(), source })?;
            if !is_png(&image) {
                return Err(CardServiceError::AvatarNotPng(avatar.clone()));
            }
            if mode == ExportMode::AsImported {
                let same = extract_card_from_png(&image)
                    .is_ok_and(|held| portable_fields(&held) == portable_fields(&data));
                if same {
                    return Ok(Rendered { bytes: image, format, fidelity: Fidelity::AsImported });
                }
            }
            let bytes = embed_card_in_png(&image, &data).map_err(|error| match error {
                CardError::NotPng => CardServiceError::AvatarNotPng(avatar.clone()),
                other => CardServiceError::Card(other),
            })?;
            Ok(Rendered { bytes, format, fidelity: Fidelity::ImageKept })
        }
    }
}

/// What an export wrote, or would write.
#[derive(Debug, Clone)]
pub struct Exported {
    pub path: PathBuf,
    pub format: ExportFormat,
    pub fidelity: Fidelity,
    pub bytes: usize,
    /// False when the file already held exactly these bytes.
    pub changed: bool,
    /// What the card holds that HouseCat does not use (see [`kept_as_imported`]).
    pub kept: Vec<String>,
}

/// Write a card to `destination`. A preview renders the bytes, with every
/// refusal a real export gives, and writes nothing.
pub fn export_card(
    db: &Database,
    card_id: &Uuid,
    destination: &Path,
    format: ExportFormat,
    mode: ExportMode,
    store: Store,
) -> Result<Exported> {
    let card = get_card(db, card_id)?;
    let rendered = render_export(&card, format, mode)?;
    let changed = std::fs::read(destination).map_or(true, |existing| existing != rendered.bytes);
    if store == Store::Write && changed {
        std::fs::write(destination, &rendered.bytes)
            .map_err(|source| CardServiceError::Write { path: destination.to_path_buf(), source })?;
    }
    Ok(Exported {
        path: destination.to_path_buf(),
        format: rendered.format,
        fidelity: rendered.fidelity,
        bytes: rendered.bytes.len(),
        changed,
        kept: kept_as_imported(&card.data),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{LanguageCode, Project};

    const V2: &str = "{\n    \"spec\": \"chara_card_v2\",\n    \"spec_version\": \"2.0\",\n    \"name\": \"Mika\",\n    \"personality\": \"Brash.\",\n    \"fav\": false,\n    \"data\": {\n        \"name\": \"Mika\",\n        \"personality\": \"Brash.\",\n        \"talkativeness\": 0.50,\n        \"extensions\": { \"depth_prompt\": { \"depth\": 4 } },\n        \"character_book\": { \"entries\": [ { \"keys\": [\"Sora\"] } ] }\n    }\n}\n";

    fn world() -> (tempfile::TempDir, Database, Uuid) {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::new(dir.path().join("cards.db")).unwrap();
        let project = Project::new(
            "Cards".into(),
            LanguageCode::new_unchecked("en"),
            LanguageCode::new_unchecked("ja"),
            dir.path().to_path_buf(),
        );
        ProjectRepository::new(&db).create_project(&project).unwrap();
        (dir, db, project.id)
    }

    fn imported(dir: &Path, db: &Database, project: &Uuid, text: &str) -> CharacterCard {
        let path = dir.join("card.json");
        std::fs::write(&path, text).unwrap();
        import_card(db, project, &path, true, Store::Write).unwrap().card
    }

    fn json(card: &CharacterCard) -> Rendered {
        render_export(card, ExportFormat::Json, ExportMode::AsImported).unwrap()
    }

    #[test]
    fn an_untouched_import_exports_its_own_bytes() {
        let (dir, db, project) = world();
        for text in [V2, "\u{feff}{\"name\":\"Mika\",\r\n\"x\":1e2}", "{\"name\":\"M\\u00e9\",\"personality\":\"\"}"] {
            let card = imported(dir.path(), &db, &project, text);
            let rendered = json(&get_card(&db, &card.id).unwrap());
            assert_eq!(rendered.fidelity, Fidelity::AsImported);
            assert_eq!(rendered.bytes, text.as_bytes());
        }
    }

    #[test]
    fn an_edit_changes_only_the_edited_value_and_its_top_level_copy() {
        let (dir, db, project) = world();
        let card = imported(dir.path(), &db, &project, V2);
        let edit = CardEdit { personality: Some("Brash, \"quick\".".into()), ..CardEdit::default() };
        let outcome = edit_card(&db, None, &card.id, &edit, Some("note"), Store::Write).unwrap();
        assert_eq!(outcome.card.revision, 2);
        let rendered = json(&outcome.card);
        assert_eq!(rendered.fidelity, Fidelity::EditedInPlace);
        assert_eq!(
            String::from_utf8(rendered.bytes).unwrap(),
            V2.replace("\"Brash.\"", "\"Brash, \\\"quick\\\".\"")
        );
    }

    #[test]
    fn a_field_the_file_did_not_have_is_added_after_the_last_one() {
        let (dir, db, project) = world();
        let card = imported(dir.path(), &db, &project, V2);
        let edit = CardEdit { scenario: Some("A campfire.".into()), ..CardEdit::default() };
        let outcome = edit_card(&db, None, &card.id, &edit, None, Store::Write).unwrap();
        let text = String::from_utf8(json(&outcome.card).bytes).unwrap();
        assert_eq!(text, V2.replace("] }\n    }", "] },\"scenario\":\"A campfire.\"\n    }"));
    }

    #[test]
    fn a_top_level_field_that_differed_from_data_is_left_alone() {
        let (dir, db, project) = world();
        let source = "{\"personality\":\"other\",\"data\":{\"name\":\"Mika\",\"personality\":\"Brash.\"}}";
        let card = imported(dir.path(), &db, &project, source);
        let edit = CardEdit { personality: Some("Calm.".into()), ..CardEdit::default() };
        let outcome = edit_card(&db, None, &card.id, &edit, None, Store::Write).unwrap();
        assert_eq!(
            String::from_utf8(json(&outcome.card).bytes).unwrap(),
            "{\"personality\":\"other\",\"data\":{\"name\":\"Mika\",\"personality\":\"Calm.\"}}"
        );
    }

    #[test]
    fn the_import_record_never_leaves_housecat() {
        let (dir, db, project) = world();
        let card = imported(dir.path(), &db, &project, V2);
        assert!(import_record(&card.data).unwrap().text.is_some());
        for mode in [ExportMode::AsImported, ExportMode::Rewrite(CardSpec::V2), ExportMode::Rewrite(CardSpec::V3)] {
            let rendered = render_export(&card, ExportFormat::Json, mode).unwrap();
            let text = String::from_utf8(rendered.bytes).unwrap();
            assert!(!text.contains("housecat"), "{mode:?}: {text}");
            assert!(text.contains("depth_prompt"), "{mode:?}");
        }
        assert_eq!(kept_as_imported(&card.data), ["extensions.depth_prompt", "character_book (1 entry)", "1 unknown key"]);
    }

    #[test]
    fn a_card_made_here_is_written_in_housecats_v2_layout() {
        let (_dir, db, project) = world();
        let card = create_card(&db, &project, " Sora ", true, Store::Write).unwrap().card;
        assert_eq!(card.data.name, "Sora");
        let rendered = json(&card);
        assert_eq!(rendered.fidelity, Fidelity::HousecatLayout);
        let value: Value = serde_json::from_slice(&rendered.bytes).unwrap();
        assert_eq!(value["spec"], "chara_card_v2");
        assert!(!create_card(&db, &project, "Sora", true, Store::Write).unwrap().created);
    }

    #[test]
    fn an_edit_that_changes_nothing_makes_no_revision() {
        let (dir, db, project) = world();
        let card = imported(dir.path(), &db, &project, V2);
        let same = CardEdit { personality: Some("Brash.".into()), ..CardEdit::default() };
        let outcome = edit_card(&db, None, &card.id, &same, Some("nothing"), Store::Write).unwrap();
        assert!(outcome.changed.is_empty());
        assert_eq!(list_revisions(&db, &card.id).unwrap().len(), 1);
    }

    #[test]
    fn revisions_compare_field_by_field() {
        let (dir, db, project) = world();
        let card = imported(dir.path(), &db, &project, V2);
        let edit = CardEdit { personality: Some("Calm.".into()), tags: Some(vec!["lead".into()]), ..CardEdit::default() };
        edit_card(&db, None, &card.id, &edit, Some("calmer"), Store::Write).unwrap();
        let found = compare_revisions(&db, &card.id, 1, 2).unwrap();
        let fields: Vec<&str> = found.iter().map(|d| d.field.as_str()).collect();
        assert_eq!(fields, ["personality", "tags"]);
        assert_eq!(found[0].before, "Brash.");
        assert_eq!(found[0].after, "Calm.");
        assert!(compare_revisions(&db, &card.id, 2, 2).unwrap().is_empty());
        assert!(matches!(
            compare_revisions(&db, &card.id, 1, 9).unwrap_err(),
            CardServiceError::RevisionNotFound { revision: 9, .. }
        ));
    }

    // Ported from the Tauri shell's character command tests when it was
    // removed: what a save reports, and what an export refuses.

    fn saved_card(db: &Database, project: &Uuid) -> CharacterCard {
        let card = CharacterCard::new(*project, "Saved card".to_string());
        CharacterCardRepository::new(db).create_card(&card).unwrap();
        card
    }

    #[test]
    fn a_save_with_nothing_stale_reports_zero_stale_lines() {
        let (_dir, db, project) = world();
        let card = saved_card(&db, &project);
        let edited = CharacterCardData { name: "Saved card".to_string(), ..Default::default() };

        let result = save_card(&db, &project, &card.id, &edited, None, None).unwrap();

        assert_eq!(result.stale_segment_count, Some(0));
        assert_eq!(result.card.revision, 2);
    }

    #[test]
    fn a_failed_stale_count_does_not_undo_a_committed_save() {
        let (_dir, db, project) = world();
        let card = saved_card(&db, &project);
        db.get().unwrap().execute_batch("DROP TABLE segments").unwrap();
        let edited = CharacterCardData {
            name: "Saved card".to_string(),
            personality: "updated".to_string(),
            ..Default::default()
        };

        let result = save_card(&db, &project, &card.id, &edited, None, Some("updated voice")).unwrap();

        assert_eq!(result.card.revision, 2);
        assert_eq!(result.stale_segment_count, None, "the count is unknown, not zero");
        let repo = CharacterCardRepository::new(&db);
        assert_eq!(repo.get_card(&card.id).unwrap().unwrap().revision, 2);
        assert_eq!(repo.list_revisions(&card.id).unwrap().len(), 2);
    }

    #[test]
    fn a_save_whose_transaction_fails_is_an_error_and_keeps_the_old_revision() {
        let (_dir, db, project) = world();
        let card = saved_card(&db, &project);
        db.get().unwrap().execute_batch("DROP TABLE character_card_revisions").unwrap();
        let edited = CharacterCardData { name: "Failed save".to_string(), ..Default::default() };

        assert!(save_card(&db, &project, &card.id, &edited, None, None).is_err());
        let kept = CharacterCardRepository::new(&db).get_card(&card.id).unwrap().unwrap();
        assert_eq!((kept.revision, kept.data.name.as_str()), (1, "Saved card"));
    }

    /// A real 1x1 PNG, so a PNG export takes the path a user's avatar takes.
    const TINY_PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

    fn exportable(db: &Database, project: &Uuid, avatar: Option<&Path>) -> CharacterCard {
        let mut card = CharacterCard::new(*project, "Ines".to_string());
        card.data.description = "A tired detective.".to_string();
        card.avatar_path = avatar.map(|path| path.to_string_lossy().to_string());
        CharacterCardRepository::new(db).create_card(&card).unwrap();
        card
    }

    #[test]
    fn a_png_export_needs_an_avatar_and_writes_nothing_without_one() {
        let (dir, db, project) = world();
        let card = exportable(&db, &project, None);
        let destination = dir.path().join("ines.png");

        let error = export_card(&db, &card.id, &destination, ExportFormat::Png, ExportMode::AsImported, Store::Write)
            .unwrap_err();

        assert!(matches!(error, CardServiceError::NoAvatar), "{error}");
        assert!(error.to_string().contains("JSON"), "the refusal names the way out: {error}");
        assert!(!destination.exists());
    }

    #[test]
    fn a_png_export_refuses_a_jpeg_avatar_and_writes_nothing() {
        let (dir, db, project) = world();
        let avatar = dir.path().join("ines.jpg");
        std::fs::write(&avatar, b"\xff\xd8\xff\xe0 jpeg bytes").unwrap();
        let card = exportable(&db, &project, Some(&avatar));
        let destination = dir.path().join("ines.png");

        let error = export_card(&db, &card.id, &destination, ExportFormat::Png, ExportMode::AsImported, Store::Write)
            .unwrap_err();

        assert!(matches!(error, CardServiceError::AvatarNotPng(_)), "{error}");
        assert!(error.to_string().contains("not a PNG"), "{error}");
        assert!(!destination.exists());
    }

    #[test]
    fn a_png_export_embeds_the_card_in_the_avatar_and_json_writes_the_v2_envelope() {
        use base64::Engine as _;
        let (dir, db, project) = world();
        let avatar = dir.path().join("ines.png");
        std::fs::write(&avatar, base64::engine::general_purpose::STANDARD.decode(TINY_PNG).unwrap()).unwrap();
        let card = exportable(&db, &project, Some(&avatar));

        let png = dir.path().join("ines-card.png");
        export_card(&db, &card.id, &png, ExportFormat::Png, ExportMode::AsImported, Store::Write).unwrap();
        let held = extract_card_from_png(&std::fs::read(&png).unwrap()).unwrap();
        assert_eq!((held.name.as_str(), held.description.as_str()), ("Ines", "A tired detective."));

        let json_path = dir.path().join("ines.json");
        export_card(&db, &card.id, &json_path, ExportFormat::Json, ExportMode::AsImported, Store::Write).unwrap();
        let written = std::fs::read_to_string(&json_path).unwrap();
        assert_eq!(parse_card_json(&written).unwrap().name, "Ines");
        assert!(written.contains("chara_card_v2"), "{written}");
    }
}
