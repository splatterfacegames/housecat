//! Character and phase management, card import and export.
//!
//! This is the orchestration layer over [`CharacterRepository`]. It owns four
//! jobs:
//!
//! 1. **CRUD** for characters, phases, aliases and project links. Thin: the
//!    repository does the storing, this module does the sequencing and the
//!    small amount of policy (key derivation, default-phase bookkeeping).
//! 2. **SillyTavern card import.** The card is parsed with
//!    [`crate::models::sillytavern`], its raw JSON is stored **verbatim** in
//!    `character_phases.card_json`, and a [`VoiceSpec`] distilled from it is
//!    stored alongside. A phase is a card plus a voice spec.
//! 3. **Legacy ingest.** A one-shot, idempotent, marker-guarded copy of the
//!    file-based cards under `.housecat/characters/` into the database. It
//!    **copies and never deletes**: the files stay exactly where they are, so
//!    rolling back is reverting the binary.
//! 4. **Export back to files**, so the git-friendliness that motivated the file
//!    layer survives. `.housecat/characters/` becomes a materialised,
//!    committable view of the database, written on demand.
//!
//! ## Which character system is authoritative
//!
//! The database is (locked decision 1 of `MILESTONE-B-PLAN.md`). The
//! `.housecat/characters/` tree that [`crate::character`] reads and writes is
//! now an import/export format. Every card ingested from it keeps its 8-hex
//! short id in `character_phases.legacy_file_id`, which is what makes both the
//! re-ingest and the round-trip back out to a file stable.
//!
//! ## What this module refuses to do
//!
//! It never invents voice. Card distillation leaves `formality`,
//! `speech_patterns`, `pronouns` and `sentence_endings` empty because a
//! SillyTavern card does not state them; see
//! [`crate::models::sillytavern::distill`]. It never infers a phase boundary —
//! that is `services::voice`'s exclusive job, and it requires an explicit
//! anchor.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use rusqlite::OptionalExtension;
use serde::Deserialize;
use uuid::Uuid;

use crate::character::{CharacterCard as LegacyCard, CharacterVoiceProfile};
use crate::db::{CharacterRepository, Database, DbError};
use crate::models::{
    distill, CardFormat, Character, CharacterAlias, CharacterCardV2, CharacterPhase,
    ProjectCharacter, VoiceSpec,
};

// ============================================================
// Errors
// ============================================================

/// Errors raised by the character service.
#[derive(Debug, thiserror::Error)]
pub enum CharacterServiceError {
    /// A database operation failed.
    #[error(transparent)]
    Database(#[from] DbError),

    /// A file could not be read or written.
    #[error("{action} {path}: {source}")]
    Io {
        /// What was being attempted, e.g. `"reading"`.
        action: &'static str,
        /// The path involved.
        path: PathBuf,
        /// The underlying error.
        source: std::io::Error,
    },

    /// The supplied card text is not JSON at all.
    #[error("card is not valid JSON: {0}")]
    InvalidJson(#[source] serde_json::Error),

    /// The card carries no name and the caller supplied none, so there is
    /// nothing to name the character after. Guessing one would be worse.
    #[error("card has no name; supply one explicitly")]
    CardHasNoName,

    /// No character with that id.
    #[error("character not found: {0}")]
    CharacterNotFound(Uuid),

    /// No phase with that id.
    #[error("phase not found: {0}")]
    PhaseNotFound(Uuid),
}

/// Result alias for this module.
pub type Result<T> = std::result::Result<T, CharacterServiceError>;

fn io_err<'a>(
    action: &'static str,
    path: &'a Path,
) -> impl FnOnce(std::io::Error) -> CharacterServiceError + 'a {
    move |source| CharacterServiceError::Io {
        action,
        path: path.to_path_buf(),
        source,
    }
}

// ============================================================
// Character CRUD
// ============================================================

/// Create a character.
///
/// `key` is the portable slug that translation units carry in
/// `voice_character_key`; it is UNIQUE, so a clash is a constraint error rather
/// than a silent overwrite. Use [`get_or_create_character`] when reuse is the
/// intent.
pub fn create_character(db: &Database, key: &str, name: &str) -> Result<Character> {
    let character = Character::new(key.to_string(), name.to_string());
    CharacterRepository::new(db).create_character(&character)?;
    Ok(character)
}

/// Fetch the character with `key`, creating it with `name` if it does not
/// exist. Returns `(character, created)`.
///
/// This is the shared entry point for both card import and legacy ingest: a
/// second card for a character that already exists must become another phase of
/// that character, never a duplicate character.
pub fn get_or_create_character(db: &Database, key: &str, name: &str) -> Result<(Character, bool)> {
    let repo = CharacterRepository::new(db);
    if let Some(existing) = repo.get_character_by_key(key)? {
        return Ok((existing, false));
    }
    let character = Character::new(key.to_string(), name.to_string());
    repo.create_character(&character)?;
    Ok((character, true))
}

/// Persist an edited character. `updated_at` is stamped by the repository.
pub fn update_character(db: &Database, character: &Character) -> Result<()> {
    CharacterRepository::new(db).update_character(character)?;
    Ok(())
}

/// Delete a character. Phases, aliases, project links and phase boundaries
/// cascade; affected segments lose their speaker rather than keeping a dangling
/// one.
pub fn delete_character(db: &Database, id: &Uuid) -> Result<()> {
    CharacterRepository::new(db).delete_character(id)?;
    Ok(())
}

/// Get a character by id.
pub fn get_character(db: &Database, id: &Uuid) -> Result<Option<Character>> {
    Ok(CharacterRepository::new(db).get_character(id)?)
}

/// Get a character by its portable key.
pub fn get_character_by_key(db: &Database, key: &str) -> Result<Option<Character>> {
    Ok(CharacterRepository::new(db).get_character_by_key(key)?)
}

/// List every character in the library.
pub fn list_characters(db: &Database) -> Result<Vec<Character>> {
    Ok(CharacterRepository::new(db).list_characters()?)
}

/// List the characters linked into a project.
pub fn list_characters_for_project(db: &Database, project_id: &Uuid) -> Result<Vec<Character>> {
    Ok(CharacterRepository::new(db).list_characters_for_project(project_id)?)
}

/// Set (or clear) the phase that applies when no boundary covers a segment.
///
/// `characters.default_phase_id` deliberately has no foreign key — it would be
/// circular with `character_phases.character_id` — so the phase is validated
/// here instead.
pub fn set_default_phase(
    db: &Database,
    character_id: &Uuid,
    phase_id: Option<&Uuid>,
) -> Result<Character> {
    let repo = CharacterRepository::new(db);
    let mut character = repo
        .get_character(character_id)?
        .ok_or(CharacterServiceError::CharacterNotFound(*character_id))?;

    if let Some(phase_id) = phase_id {
        let phase = repo
            .get_phase(phase_id)?
            .ok_or(CharacterServiceError::PhaseNotFound(*phase_id))?;
        if phase.character_id != *character_id {
            return Err(CharacterServiceError::PhaseNotFound(*phase_id));
        }
    }

    character.default_phase_id = phase_id.copied();
    repo.update_character(&character)?;
    Ok(character)
}

// ============================================================
// Phase CRUD
// ============================================================

/// Create a phase for a character.
///
/// `phase_index` defaults to the number of phases the character already has, so
/// phases created in narrative order stay in narrative order. The index carries
/// no uniqueness constraint (that would make reordering impossible without a
/// transient collision), so it is advisory.
pub fn create_phase(
    db: &Database,
    character_id: &Uuid,
    key: &str,
    name: &str,
    phase_index: Option<i32>,
) -> Result<CharacterPhase> {
    let repo = CharacterRepository::new(db);
    if repo.get_character(character_id)?.is_none() {
        return Err(CharacterServiceError::CharacterNotFound(*character_id));
    }

    let index = match phase_index {
        Some(i) => i,
        None => repo.list_phases(character_id)?.len() as i32,
    };

    let phase = CharacterPhase::new(*character_id, key.to_string(), name.to_string(), index);
    repo.create_phase(&phase)?;
    Ok(phase)
}

/// Persist an edited phase. `card_json` is written back verbatim.
pub fn update_phase(db: &Database, phase: &CharacterPhase) -> Result<()> {
    CharacterRepository::new(db).update_phase(phase)?;
    Ok(())
}

/// Replace a phase's distilled voice spec, leaving the imported card untouched.
pub fn set_phase_voice_spec(db: &Database, phase_id: &Uuid, spec: VoiceSpec) -> Result<CharacterPhase> {
    let repo = CharacterRepository::new(db);
    let mut phase = repo
        .get_phase(phase_id)?
        .ok_or(CharacterServiceError::PhaseNotFound(*phase_id))?;
    phase.voice_spec = Some(spec);
    repo.update_phase(&phase)?;
    Ok(phase)
}

/// Delete a phase.
pub fn delete_phase(db: &Database, id: &Uuid) -> Result<()> {
    CharacterRepository::new(db).delete_phase(id)?;
    Ok(())
}

/// Get a phase by id.
pub fn get_phase(db: &Database, id: &Uuid) -> Result<Option<CharacterPhase>> {
    Ok(CharacterRepository::new(db).get_phase(id)?)
}

/// List a character's phases in narrative order.
pub fn list_phases(db: &Database, character_id: &Uuid) -> Result<Vec<CharacterPhase>> {
    Ok(CharacterRepository::new(db).list_phases(character_id)?)
}

// ============================================================
// Aliases
// ============================================================

/// Register a speaker tag that resolves to a character. `project_id` of `None`
/// makes it global.
///
/// The normalized form is derived by [`crate::models::normalize_alias`], the
/// same function the lookup uses, so storage and lookup cannot drift.
pub fn add_alias(
    db: &Database,
    character_id: &Uuid,
    project_id: Option<Uuid>,
    alias: &str,
) -> Result<CharacterAlias> {
    let record = CharacterAlias::new(*character_id, project_id, alias.to_string());
    CharacterRepository::new(db).add_alias(&record)?;
    Ok(record)
}

/// The alias already registered for this tag in this scope (`None` is the
/// global scope), whichever character it resolves to. Matching is on the
/// normalized form, as lookup is.
pub fn find_alias(db: &Database, project_id: Option<Uuid>, alias: &str) -> Result<Option<CharacterAlias>> {
    let normalized = crate::models::normalize_alias(alias);
    let conn = db.get()?;
    let found: Option<(String, String)> = conn
        .query_row(
            "SELECT id, character_id FROM character_aliases
             WHERE alias_normalized = ?1 AND project_id IS ?2",
            rusqlite::params![normalized, project_id.map(|id| id.to_string())],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(DbError::from)?;
    drop(conn);
    let Some((id, character_id)) = found else { return Ok(None) };
    let (Ok(id), Ok(character_id)) = (Uuid::parse_str(&id), Uuid::parse_str(&character_id)) else {
        return Ok(None);
    };
    Ok(list_aliases(db, &character_id)?.into_iter().find(|alias| alias.id == id))
}

/// Remove an alias by id.
pub fn remove_alias(db: &Database, id: &Uuid) -> Result<()> {
    CharacterRepository::new(db).delete_alias(id)?;
    Ok(())
}

/// List every alias of a character.
pub fn list_aliases(db: &Database, character_id: &Uuid) -> Result<Vec<CharacterAlias>> {
    Ok(CharacterRepository::new(db).list_aliases(character_id)?)
}

/// List the aliases in force in a project: the project's own plus every global
/// one.
pub fn list_aliases_for_project(db: &Database, project_id: &Uuid) -> Result<Vec<CharacterAlias>> {
    Ok(CharacterRepository::new(db).list_aliases_for_project(project_id)?)
}

/// Resolve a raw speaker tag to a character. An unknown tag yields `None` —
/// work-queue material, never a guess.
pub fn resolve_speaker(db: &Database, project_id: &Uuid, speaker_raw: &str) -> Result<Option<Character>> {
    Ok(CharacterRepository::new(db).resolve_speaker(project_id, speaker_raw)?)
}

// ============================================================
// Project links
// ============================================================

/// Link a character into a project. Re-linking updates the project-specific
/// default phase rather than failing.
pub fn link_to_project(
    db: &Database,
    project_id: &Uuid,
    character_id: &Uuid,
    default_phase_id: Option<&Uuid>,
) -> Result<()> {
    let repo = CharacterRepository::new(db);
    if repo.get_character(character_id)?.is_none() {
        return Err(CharacterServiceError::CharacterNotFound(*character_id));
    }
    if let Some(phase_id) = default_phase_id {
        let phase = repo
            .get_phase(phase_id)?
            .ok_or(CharacterServiceError::PhaseNotFound(*phase_id))?;
        if phase.character_id != *character_id {
            return Err(CharacterServiceError::PhaseNotFound(*phase_id));
        }
    }

    // Validate every optional foreign key before the upsert. This leaves an
    // existing project link untouched when an invalid phase was supplied.
    repo.link_character_to_project(project_id, character_id, default_phase_id)?;
    Ok(())
}

/// Unlink a character from a project. The character survives — it is
/// library-global.
pub fn unlink_from_project(db: &Database, project_id: &Uuid, character_id: &Uuid) -> Result<()> {
    CharacterRepository::new(db).unlink_character_from_project(project_id, character_id)?;
    Ok(())
}

/// List every character link in a project.
pub fn list_project_characters(db: &Database, project_id: &Uuid) -> Result<Vec<ProjectCharacter>> {
    Ok(CharacterRepository::new(db).list_project_characters(project_id)?)
}

// ============================================================
// SillyTavern card import
// ============================================================

/// Where an imported card should land.
///
/// Every field is optional and [`Default`] is derived, so the common case is
/// `CardImport::default()` — create the character from the card's own name and
/// give it one phase.
#[derive(Debug, Clone, Default)]
pub struct CardImport {
    /// Attach the card to this existing character. Takes precedence over
    /// [`Self::character_key`].
    pub character_id: Option<Uuid>,
    /// Portable key of the character to attach to or create. Defaults to a slug
    /// of the card's name. If a character with this key exists it is reused, so
    /// importing a second card for the same character adds a phase rather than
    /// forking the identity.
    pub character_key: Option<String>,
    /// Display name to use when creating the character. Defaults to the card's
    /// own name.
    pub character_name: Option<String>,
    /// Portable key of the new phase. Defaults to `"default"`, uniquified
    /// within the character if taken.
    pub phase_key: Option<String>,
    /// Display name of the new phase. Defaults to the card's
    /// `character_version`, or `"Default"`.
    pub phase_name: Option<String>,
    /// Narrative order. Defaults to the number of phases already present.
    pub phase_index: Option<i32>,
    /// Link the character into this project once imported.
    pub project_id: Option<Uuid>,
    /// Make the new phase the character's default. Applied automatically when
    /// the character has no default phase yet.
    pub set_as_default_phase: bool,
}

/// The outcome of importing one card.
#[derive(Debug, Clone)]
pub struct ImportedCard {
    /// The character the card landed on.
    pub character: Character,
    /// The phase the card became.
    pub phase: CharacterPhase,
    /// Whether the character was created rather than reused.
    pub created_character: bool,
}

/// Import a SillyTavern character card from its JSON text.
///
/// The card is parsed leniently — V1 flat, V2 and V3 layouts all work, and
/// every field is optional — but `raw_json` itself is stored **byte for byte**
/// in `character_phases.card_json`. Nothing is rewritten, so an import can
/// always be re-distilled or exported unchanged, and a field this version does
/// not understand is not a field this version can lose.
///
/// The distilled [`VoiceSpec`] is a faithful projection of the card, never an
/// interpretation of it: see [`crate::models::sillytavern::distill`].
pub fn import_sillytavern_card(db: &Database, raw_json: &str, opts: &CardImport) -> Result<ImportedCard> {
    let card = CharacterCardV2::from_json_str(raw_json).map_err(CharacterServiceError::InvalidJson)?;
    let format = card_format_of(&card);
    let spec = distill(&card);

    let card_name = card.data.name.trim();
    let name = opts
        .character_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or(if card_name.is_empty() { None } else { Some(card_name) })
        .ok_or(CharacterServiceError::CardHasNoName)?
        .to_string();

    let repo = CharacterRepository::new(db);

    // Resolve the character: explicit id, then explicit or derived key.
    let (character, created_character) = match opts.character_id {
        Some(id) => (
            repo.get_character(&id)?
                .ok_or(CharacterServiceError::CharacterNotFound(id))?,
            false,
        ),
        None => {
            let key = opts
                .character_key
                .clone()
                .unwrap_or_else(|| slugify_or(&name, "character"));
            get_or_create_character(db, &key, &name)?
        }
    };

    // A card's `character_version` is a card revision, not a narrative phase, so
    // it is deliberately not used as the key. Unnamed phases are just
    // "default", uniquified.
    let phase_base = opts.phase_key.clone().unwrap_or_else(|| "default".to_string());
    let phase_key = unique_phase_key(&repo, &character.id, &phase_base)?;

    let phase_name = opts
        .phase_name
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            let v = card.data.character_version.trim();
            if v.is_empty() {
                "Default".to_string()
            } else {
                v.to_string()
            }
        });

    let index = match opts.phase_index {
        Some(i) => i,
        None => repo.list_phases(&character.id)?.len() as i32,
    };

    let mut phase = CharacterPhase::new(character.id, phase_key, phase_name, index);
    phase.description = if spec.summary.is_empty() {
        None
    } else {
        Some(spec.summary.clone())
    };
    phase.card_format = Some(format);
    // Verbatim. This is the whole point of the column.
    phase.card_json = Some(raw_json.to_string());
    phase.voice_spec = Some(spec);
    repo.create_phase(&phase)?;

    let character = apply_default_phase(db, character, &phase, opts.set_as_default_phase)?;

    if let Some(project_id) = opts.project_id {
        // A new phase becomes the project's default for this character only
        // when asked, or when the character is new to the project: importing
        // a character's later phase must not move every unbounded line of
        // theirs into it.
        let linked = list_project_characters(db, &project_id)?
            .iter()
            .any(|link| link.character_id == character.id);
        if opts.set_as_default_phase || !linked {
            repo.link_character_to_project(&project_id, &character.id, Some(&phase.id))?;
        }
        // Schema 11: a card is the editable sheet of a character's phase, so
        // the imported card becomes this phase's sheet in the project (its
        // brief is what the editor, the voice check and MT read for the
        // phase's lines). A card that does not parse as a card keeps only the
        // phase's verbatim copy.
        if let Ok(data) = crate::parser::parse_card_json(raw_json) {
            let mut card = crate::models::CharacterCard::new(project_id, data.name.clone());
            card.data = data;
            card.character_id = Some(character.id);
            card.phase_id = Some(phase.id);
            crate::db::CharacterCardRepository::new(db).create_card(&card)?;
        }
    }

    Ok(ImportedCard {
        character,
        phase,
        created_character,
    })
}

/// The existing character an import with these options would attach to only
/// because its key is derived from a name (no `character_id` and no
/// `character_key` given). A name alone does not identify a character, so a
/// caller that must not guess refuses when this is `Some`.
pub fn character_matched_by_name_only(db: &Database, raw_json: &str, opts: &CardImport) -> Result<Option<Character>> {
    if opts.character_id.is_some() || opts.character_key.is_some() {
        return Ok(None);
    }
    let card = CharacterCardV2::from_json_str(raw_json).map_err(CharacterServiceError::InvalidJson)?;
    let card_name = card.data.name.trim();
    let Some(name) = opts
        .character_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or(if card_name.is_empty() { None } else { Some(card_name) })
    else {
        return Ok(None);
    };
    Ok(CharacterRepository::new(db).get_character_by_key(&slugify_or(name, "character"))?)
}

/// The phase an earlier import of exactly this card text made on the
/// character these options name, if there is one. Importing a card always
/// adds a phase, so an import that means to be safe to repeat asks this
/// first: the same bytes on the same character are the same card.
pub fn find_imported_card(db: &Database, raw_json: &str, opts: &CardImport) -> Result<Option<ImportedCard>> {
    let card = CharacterCardV2::from_json_str(raw_json).map_err(CharacterServiceError::InvalidJson)?;
    let repo = CharacterRepository::new(db);
    let character = match opts.character_id {
        Some(id) => repo.get_character(&id)?,
        None => {
            let card_name = card.data.name.trim();
            let name = opts
                .character_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or(if card_name.is_empty() { None } else { Some(card_name) });
            let key = opts.character_key.clone().or_else(|| name.map(|name| slugify_or(name, "character")));
            match key {
                Some(key) => repo.get_character_by_key(&key)?,
                None => None,
            }
        }
    };
    let Some(character) = character else { return Ok(None) };
    let phase = repo
        .list_phases(&character.id)?
        .into_iter()
        .find(|phase| phase.card_json.as_deref() == Some(raw_json));
    Ok(phase.map(|phase| ImportedCard { character, phase, created_character: false }))
}

/// Import a SillyTavern card from a `.json` file on disk.
///
/// PNG-embedded cards are out of scope for this milestone; this reads JSON
/// only. The file is read, never modified.
pub fn import_sillytavern_file(db: &Database, path: &Path, opts: &CardImport) -> Result<ImportedCard> {
    let raw = fs::read_to_string(path).map_err(io_err("reading", path))?;
    import_sillytavern_card(db, &raw, opts)
}

/// A card that declares itself V3 is recorded as V3; everything else — V2, V1
/// flat, vendor variants — is recorded as V2. The verbatim JSON is the real
/// record of what arrived.
fn card_format_of(card: &CharacterCardV2) -> CardFormat {
    match card.spec.trim() {
        "chara_card_v3" => CardFormat::SillytavernV3,
        _ => CardFormat::SillytavernV2,
    }
}

// ============================================================
// Legacy file ingest
// ============================================================

/// `app_settings` key prefix for the one-shot ingest marker.
const LEGACY_INGEST_MARKER: &str = "character_legacy_ingest";

/// Key in [`VoiceSpec::extra`] holding the group directory a legacy card came
/// from, so an export puts it back where it was instead of beside it.
const EXTRA_LEGACY_GROUP_DIR: &str = "legacy_group_dir";

/// The result of a legacy ingest.
#[derive(Debug, Clone, Default)]
pub struct LegacyIngest {
    /// False when the marker was already present and nothing was attempted.
    pub ran: bool,
    /// Card files found on disk.
    pub cards_seen: usize,
    /// Characters created. Characters that already existed were reused.
    pub characters_created: usize,
    /// Phases created, one per newly ingested card.
    pub phases_created: usize,
    /// Cards already in the database, matched by `legacy_file_id`.
    pub skipped_existing: usize,
    /// Files that could not be read or parsed, with the reason. A bad file is
    /// reported, not fatal: one unreadable card must not block the rest.
    pub unreadable: Vec<(PathBuf, String)>,
}

/// Whether the one-shot legacy ingest has already run for a project, and when.
pub fn legacy_ingest_marker(db: &Database, project_id: &Uuid) -> Result<Option<String>> {
    let conn = db.get()?;
    let value: Option<String> = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = ?",
            [marker_key(project_id)],
            |row| row.get(0),
        )
        .optional()
        .map_err(DbError::from)?;
    Ok(value)
}

/// Copy every `.housecat/characters/**/*.json` card in `project_path` into the
/// database, once.
///
/// Guarded by a marker row in `app_settings`, so it is a no-op on every call
/// after the first for a given project. Within a single run it is also
/// idempotent by construction: a card whose short id is already present in
/// `character_phases.legacy_file_id` is skipped, which is what
/// [`ingest_legacy_cards_forced`] relies on.
///
/// **Nothing is deleted or modified on disk.** The cards are copied; the files
/// stay exactly as they were, so rolling this change back is reverting the
/// binary and nothing else. There is deliberately no code path in this module
/// that removes a file.
pub fn ingest_legacy_cards(db: &Database, project_id: &Uuid, project_path: &Path) -> Result<LegacyIngest> {
    if legacy_ingest_marker(db, project_id)?.is_some() {
        return Ok(LegacyIngest::default());
    }
    let report = ingest_legacy_cards_forced(db, project_id, project_path)?;
    write_marker(db, project_id)?;
    Ok(report)
}

/// Run the legacy ingest ignoring the marker.
///
/// Still idempotent: cards already ingested are matched by their short id in
/// `legacy_file_id` and skipped, so re-running imports nothing new. Exposed for
/// the case where cards were added to the tree after the first ingest.
pub fn ingest_legacy_cards_forced(
    db: &Database,
    project_id: &Uuid,
    project_path: &Path,
) -> Result<LegacyIngest> {
    let base = project_path.join(".housecat").join("characters");
    let mut report = LegacyIngest {
        ran: true,
        ..Default::default()
    };

    if !base.is_dir() {
        return Ok(report);
    }

    let mut files = Vec::new();
    collect_card_files(&base, None, &mut files)?;
    report.cards_seen = files.len();

    let repo = CharacterRepository::new(db);

    for found in files {
        let raw = match fs::read_to_string(&found.path) {
            Ok(raw) => raw,
            Err(e) => {
                report.unreadable.push((found.path.clone(), e.to_string()));
                continue;
            }
        };

        let card: LegacyCardFile = match serde_json::from_str(&raw) {
            Ok(card) => card,
            Err(e) => {
                report.unreadable.push((found.path.clone(), e.to_string()));
                continue;
            }
        };

        let legacy_id = card.id.trim().to_string();
        if legacy_id.is_empty() {
            report
                .unreadable
                .push((found.path.clone(), "card has no id".to_string()));
            continue;
        }

        // Idempotence, independent of the marker.
        if let Some(existing) = repo.get_phase_by_legacy_file_id(&legacy_id)? {
            report.skipped_existing += 1;
            // Keep the project link current even for a card ingested earlier
            // through another project's tree.
            repo.link_character_to_project(project_id, &existing.character_id, Some(&existing.id))?;
            continue;
        }

        let name = if card.name.trim().is_empty() {
            format!("card-{}", legacy_id)
        } else {
            card.name.trim().to_string()
        };
        let group = card
            .group
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| found.group_name.clone());

        let key = match group.as_deref() {
            Some(g) => format!("{}/{}", slugify_or(g, "group"), slugify_or(&name, "character")),
            None => slugify_or(&name, "character"),
        };

        let (mut character, created) = get_or_create_character(db, &key, &name)?;
        if created {
            report.characters_created += 1;
            if character.series.is_none() && group.is_some() {
                character.series = group.clone();
                repo.update_character(&character)?;
            }
        }

        // The provided conversion carries all five CharacterVoiceProfile fields
        // into the VoiceSpec superset; nothing here maps them by hand.
        let profile: CharacterVoiceProfile = card.voice_profile.into();
        let mut spec = VoiceSpec::from(&profile);
        spec.vocabulary_notes = card.vocabulary_notes.clone();
        if let Some(dir) = &found.group_dir {
            spec.extra.insert(EXTRA_LEGACY_GROUP_DIR.to_string(), dir.clone());
        }

        let phase_key = unique_phase_key(&repo, &character.id, "default")?;
        let mut phase = CharacterPhase::new(character.id, phase_key, "Default".to_string(), 0);
        phase.card_format = Some(CardFormat::Housecat);
        // The legacy file, verbatim, for the same reason a SillyTavern card is
        // kept verbatim: it is the only complete record of what was imported.
        phase.card_json = Some(raw);
        phase.voice_spec = Some(spec);
        phase.example_segment_ids = card.example_segment_ids.into_vec();
        phase.legacy_file_id = Some(legacy_id);
        phase.created_at = parse_timestamp(card.created_at.as_deref());
        phase.updated_at = parse_timestamp(card.updated_at.as_deref());
        repo.create_phase(&phase)?;
        report.phases_created += 1;

        let character = apply_default_phase(db, character, &phase, false)?;
        repo.link_character_to_project(project_id, &character.id, Some(&phase.id))?;
    }

    Ok(report)
}

fn marker_key(project_id: &Uuid) -> String {
    format!("{}/{}", LEGACY_INGEST_MARKER, project_id)
}

fn write_marker(db: &Database, project_id: &Uuid) -> Result<()> {
    let conn = db.get()?;
    let now = Utc::now().to_rfc3339();
    conn.execute(
        "INSERT OR REPLACE INTO app_settings (key, value, updated_at) VALUES (?, ?, ?)",
        rusqlite::params![marker_key(project_id), now, now],
    )
    .map_err(DbError::from)?;
    Ok(())
}

/// A card file found on disk, with the group it was found under.
struct FoundCard {
    path: PathBuf,
    /// Display name from the directory's `_group.json`, if any.
    group_name: Option<String>,
    /// The directory name itself, so an export can put the card back.
    group_dir: Option<String>,
}

/// Walk a `.housecat/characters` tree collecting card files.
///
/// Files whose name starts with `_` are metadata (`_group.json`), not cards.
/// Entries are visited in sorted order so an ingest is reproducible.
fn collect_card_files(dir: &Path, group: Option<&FoundGroup>, out: &mut Vec<FoundCard>) -> Result<()> {
    let read = fs::read_dir(dir).map_err(io_err("reading", dir))?;
    let mut entries: Vec<PathBuf> = read.flatten().map(|e| e.path()).collect();
    entries.sort();

    // A directory describes itself through _group.json.
    let here = read_group_metadata(dir).or_else(|| group.cloned());

    for path in entries {
        if path.is_dir() {
            collect_card_files(&path, here.as_ref(), out)?;
            continue;
        }

        let Some(filename) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if filename.starts_with('_') || !filename.ends_with(".json") {
            continue;
        }

        out.push(FoundCard {
            path,
            group_name: here.as_ref().map(|g| g.name.clone()),
            group_dir: here.as_ref().map(|g| g.dir.clone()),
        });
    }

    Ok(())
}

#[derive(Clone)]
struct FoundGroup {
    name: String,
    dir: String,
}

fn read_group_metadata(dir: &Path) -> Option<FoundGroup> {
    let meta_path = dir.join("_group.json");
    let raw = fs::read_to_string(&meta_path).ok()?;
    let meta: LegacyGroupFile = serde_json::from_str(&raw).ok()?;
    let name = meta.name.trim();
    if name.is_empty() {
        return None;
    }
    Some(FoundGroup {
        name: name.to_string(),
        dir: dir.file_name()?.to_str()?.to_string(),
    })
}

/// One card file of the old `.housecat/characters` store, as it is on disk.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LegacyFileCard {
    /// The file it was read from.
    pub path: PathBuf,
    /// The card's short id (the first eight hex characters of a UUID).
    pub id: String,
    pub name: String,
    /// The group it was filed under: the card's own `group`, or the name of
    /// the directory it sits in.
    pub group: Option<String>,
    pub formality: String,
    pub speech_patterns: String,
    pub pronouns: String,
    pub sentence_endings: String,
    pub notes: String,
    pub vocabulary_notes: String,
    pub example_segment_ids: Vec<String>,
}

/// Every card file under `project_path/.housecat/characters`, read with the
/// lenient reader (it accepts what older builds actually wrote), and every
/// file that could not be read with the reason. Reads only; an absent
/// directory is no cards.
pub fn read_legacy_file_cards(project_path: &Path) -> Result<(Vec<LegacyFileCard>, Vec<(PathBuf, String)>)> {
    let base = project_path.join(".housecat").join("characters");
    let (mut cards, mut unreadable) = (Vec::new(), Vec::new());
    if !base.is_dir() {
        return Ok((cards, unreadable));
    }
    let mut files = Vec::new();
    collect_card_files(&base, None, &mut files)?;
    for found in files {
        let card: LegacyCardFile = match fs::read_to_string(&found.path)
            .map_err(|error| error.to_string())
            .and_then(|raw| serde_json::from_str(&raw).map_err(|error| error.to_string()))
        {
            Ok(card) => card,
            Err(reason) => {
                unreadable.push((found.path.clone(), reason));
                continue;
            }
        };
        let id = card.id.trim().to_string();
        if id.is_empty() {
            unreadable.push((found.path.clone(), "card has no id".to_string()));
            continue;
        }
        let group = card
            .group
            .as_deref()
            .map(str::trim)
            .filter(|group| !group.is_empty())
            .map(str::to_string)
            .or(found.group_name.clone());
        cards.push(LegacyFileCard {
            path: found.path,
            name: if card.name.trim().is_empty() { format!("card-{id}") } else { card.name.trim().to_string() },
            id,
            group,
            formality: card.voice_profile.formality,
            speech_patterns: card.voice_profile.speech_patterns,
            pronouns: card.voice_profile.pronouns,
            sentence_endings: card.voice_profile.sentence_endings,
            notes: card.voice_profile.notes,
            vocabulary_notes: card.vocabulary_notes,
            example_segment_ids: card.example_segment_ids.into_vec(),
        });
    }
    Ok((cards, unreadable))
}

// ------------------------------------------------------------
// Lenient legacy file model
// ------------------------------------------------------------
//
// Deliberately *not* `crate::character::CharacterCard`. Cards written by older
// builds are in the wild with `exampleSegmentIds` serialised as the string
// `"[]"` rather than an array, which makes the strict struct fail to
// deserialise and the file-based manager skip the card silently. An ingest that
// silently skipped a real user's only card would be worse than useless, so this
// reader accepts what is actually on disk. Repointing the file manager itself
// is a later step.

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyCardFile {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    group: Option<String>,
    #[serde(default)]
    voice_profile: LegacyVoiceProfile,
    #[serde(default)]
    vocabulary_notes: String,
    #[serde(default)]
    example_segment_ids: LooseStringList,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    updated_at: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyVoiceProfile {
    #[serde(default)]
    formality: String,
    #[serde(default)]
    speech_patterns: String,
    #[serde(default)]
    pronouns: String,
    #[serde(default)]
    sentence_endings: String,
    #[serde(default)]
    notes: String,
}

impl From<LegacyVoiceProfile> for CharacterVoiceProfile {
    fn from(p: LegacyVoiceProfile) -> Self {
        Self {
            formality: p.formality,
            speech_patterns: p.speech_patterns,
            pronouns: p.pronouns,
            sentence_endings: p.sentence_endings,
            notes: p.notes,
        }
    }
}

/// A list of ids that may have been written as an array, as a JSON-encoded
/// string, or not at all.
#[derive(Debug, Default, Deserialize)]
#[serde(untagged)]
enum LooseStringList {
    List(Vec<String>),
    Encoded(String),
    #[default]
    Missing,
}

impl LooseStringList {
    fn into_vec(self) -> Vec<String> {
        match self {
            Self::List(v) => v,
            Self::Encoded(s) => serde_json::from_str(&s).unwrap_or_default(),
            Self::Missing => Vec::new(),
        }
    }
}

#[derive(Debug, Deserialize)]
struct LegacyGroupFile {
    #[serde(default)]
    name: String,
}

fn parse_timestamp(raw: Option<&str>) -> DateTime<Utc> {
    raw.and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(Utc::now)
}

// ============================================================
// Export back to files
// ============================================================

/// What an export wrote.
#[derive(Debug, Clone, Default)]
pub struct ExportReport {
    /// Card files written, one per phase.
    pub cards_written: Vec<PathBuf>,
    /// `_group.json` files created. Existing ones are left alone.
    pub groups_created: Vec<PathBuf>,
}

/// Write every character linked to `project_id` back out to
/// `.housecat/characters/` as legacy card files.
///
/// This is what keeps the feature git-friendly: the directory becomes a
/// materialised, committable view of the database, regenerated on demand.
///
/// Properties that matter:
///
/// - **Deterministic.** File names and contents derive from database rows, not
///   from the clock, so re-exporting unchanged data produces an unchanged tree
///   and no git churn.
/// - **Stable across a round trip.** A card ingested from a file exports back
///   to the same path, because the phase kept the file's short id in
///   `legacy_file_id` and the group directory in its voice spec.
/// - **Never deletes.** A card removed from the database leaves its file
///   behind, to be removed by whoever is looking at the diff.
pub fn export_characters_to_files(
    db: &Database,
    project_id: &Uuid,
    project_path: &Path,
) -> Result<ExportReport> {
    let repo = CharacterRepository::new(db);
    let base = project_path.join(".housecat").join("characters");
    fs::create_dir_all(&base).map_err(io_err("creating", &base))?;

    let mut report = ExportReport::default();

    for character in repo.list_characters_for_project(project_id)? {
        let phases = repo.list_phases(&character.id)?;
        let multi = phases.len() > 1;

        for phase in phases {
            let spec = phase.voice_spec.clone().unwrap_or_default();

            let dir = match character.series.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                Some(series) => {
                    let dir_name = spec
                        .extra
                        .get(EXTRA_LEGACY_GROUP_DIR)
                        .cloned()
                        .unwrap_or_else(|| format!("{}-{}", slugify_or(series, "group"), short_hash(series)));
                    let dir = base.join(&dir_name);
                    fs::create_dir_all(&dir).map_err(io_err("creating", &dir))?;

                    let meta_path = dir.join("_group.json");
                    if !meta_path.exists() {
                        let meta = serde_json::json!({
                            "id": dir_name.rsplit('-').next().unwrap_or(""),
                            "name": series,
                            "description": "",
                            "createdAt": character.created_at.to_rfc3339(),
                            "updatedAt": character.updated_at.to_rfc3339(),
                        });
                        let body = serde_json::to_string_pretty(&meta).unwrap_or_default();
                        fs::write(&meta_path, body).map_err(io_err("writing", &meta_path))?;
                        report.groups_created.push(meta_path);
                    }
                    dir
                }
                None => base.clone(),
            };

            let short_id = phase
                .legacy_file_id
                .clone()
                .unwrap_or_else(|| phase.id.to_string()[..8].to_string());

            let name = if multi {
                format!("{} ({})", character.name, phase.name)
            } else {
                character.name.clone()
            };

            let card = LegacyCard {
                id: short_id.clone(),
                name,
                group: character.series.clone(),
                voice_profile: spec.to_voice_profile(),
                vocabulary_notes: spec.vocabulary_notes.clone(),
                example_segment_ids: phase.example_segment_ids.clone(),
                created_at: phase.created_at,
                updated_at: phase.updated_at,
            };

            let path = dir.join(card.filename());
            let body = serde_json::to_string_pretty(&card).unwrap_or_default();
            fs::write(&path, body).map_err(io_err("writing", &path))?;
            report.cards_written.push(path);
        }
    }

    Ok(report)
}

// ============================================================
// Helpers
// ============================================================

/// Make `phase` the character's default when asked to, or when the character
/// has no default yet — a character with phases but no default phase would give
/// every unbounded segment a NULL voice.
fn apply_default_phase(
    db: &Database,
    character: Character,
    phase: &CharacterPhase,
    forced: bool,
) -> Result<Character> {
    if forced || character.default_phase_id.is_none() {
        return set_default_phase(db, &character.id, Some(&phase.id));
    }
    Ok(character)
}

/// Find a free phase key within a character, `base`, `base-2`, `base-3`, ...
///
/// `(character_id, key)` is UNIQUE, so importing two cards without explicit
/// keys must not collide.
fn unique_phase_key(repo: &CharacterRepository<'_>, character_id: &Uuid, base: &str) -> Result<String> {
    let base = if base.trim().is_empty() { "default" } else { base.trim() };
    if repo.get_phase_by_key(character_id, base)?.is_none() {
        return Ok(base.to_string());
    }
    for n in 2..1000 {
        let candidate = format!("{}-{}", base, n);
        if repo.get_phase_by_key(character_id, &candidate)?.is_none() {
            return Ok(candidate);
        }
    }
    Ok(format!("{}-{}", base, Uuid::new_v4()))
}

/// URL-safe slug, falling back to `fallback` when nothing survives (a name like
/// `"???"` slugifies to nothing).
fn slugify_or(s: &str, fallback: &str) -> String {
    let slug: String = s
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");

    if slug.is_empty() {
        fallback.to_string()
    } else {
        slug
    }
}

/// FNV-1a, rendered as 8 hex digits to match the shape of a legacy short id.
///
/// Deterministic on purpose: a random id would rewrite the directory name on
/// every export and churn the git history the export exists to serve.
fn short_hash(input: &str) -> String {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in input.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{:08x}", hash)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_support::insert_test_project;
    use tempfile::TempDir;

    /// A real SillyTavern V2 card, with the key order, indentation and unicode
    /// of one exported by the app.
    const REAL_V2_CARD: &str = r#"{
  "spec": "chara_card_v2",
  "spec_version": "2.0",
  "data": {
    "name": "Miyako",
    "description": "A quiet transfer student who watches more than she speaks.",
    "personality": "Reserved, watchful, sharp under the surface",
    "scenario": "Third year of high school, late autumn",
    "first_mes": "...oh. You're here.",
    "mes_example": "<START>\n{{user}}: Morning.\n{{char}}: ...morning.\nMiyako: Don't stare.",
    "creator_notes": "Do not soften her.",
    "system_prompt": "",
    "post_history_instructions": "",
    "alternate_greetings": ["Hm. You came."],
    "character_book": null,
    "tags": ["kuudere", "school"],
    "creator": "someone",
    "character_version": "1.2",
    "extensions": { "depth_prompt": { "depth": 4, "prompt": "" } }
  }
}"#;

    fn legacy_card_json(id: &str, name: &str, group: &str) -> String {
        format!(
            r#"{{
  "createdAt": "2026-04-17T01:54:57.279468Z",
  "exampleSegmentIds": ["seg-a", "seg-b"],
  "group": "{group}",
  "id": "{id}",
  "name": "{name}",
  "updatedAt": "2026-04-17T01:54:57.279468Z",
  "vocabularyNotes": "Never translate 'Valkyrie' as 'shieldmaiden'.",
  "voiceProfile": {{
    "formality": "formal",
    "notes": "Half-human hybrid, guarded.",
    "pronouns": "he/him",
    "sentenceEndings": "Measured and deliberate.",
    "speechPatterns": "Dry, sarcastic, commanding."
  }}
}}"#
        )
    }

    /// Build a project tree with one grouped legacy card. Returns the temp dir
    /// and the card's path.
    fn legacy_tree(id: &str, name: &str) -> (TempDir, PathBuf) {
        let tmp = TempDir::new().unwrap();
        let group_dir = tmp
            .path()
            .join(".housecat")
            .join("characters")
            .join("ikusa-otome-valkyrie-08fdd20c");
        fs::create_dir_all(&group_dir).unwrap();
        fs::write(
            group_dir.join("_group.json"),
            r#"{"id":"08fdd20c","name":"Ikusa Otome Valkyrie","description":"","createdAt":"2026-04-17T01:54:16.807305600Z","updatedAt":"2026-04-17T01:54:16.807305600Z"}"#,
        )
        .unwrap();
        let card_path = group_dir.join(format!("{}-{}.json", slugify_or(name, "x"), id));
        fs::write(&card_path, legacy_card_json(id, name, "Ikusa Otome Valkyrie")).unwrap();
        (tmp, card_path)
    }

    // ---------------------------------------------------------
    // SillyTavern import
    // ---------------------------------------------------------

    /// The gate for this step: a real V2 card imports, and the raw JSON that
    /// arrived is what comes back out — byte for byte, not re-serialised.
    #[test]
    fn a_real_v2_card_imports_and_its_raw_json_is_preserved_byte_for_byte() {
        let db = Database::in_memory().unwrap();

        let imported = import_sillytavern_card(&db, REAL_V2_CARD, &CardImport::default()).unwrap();

        assert!(imported.created_character);
        assert_eq!(imported.character.name, "Miyako");
        assert_eq!(imported.character.key, "miyako");
        assert_eq!(imported.phase.card_format, Some(CardFormat::SillytavernV2));

        // Read back through the database, not from the in-memory struct.
        let stored = get_phase(&db, &imported.phase.id).unwrap().unwrap();
        assert_eq!(stored.card_json.as_deref(), Some(REAL_V2_CARD));

        // And the distillation is a projection of the card, never an invention.
        let spec = stored.voice_spec.unwrap();
        assert_eq!(spec.summary, "A quiet transfer student who watches more than she speaks.");
        assert_eq!(spec.personality, "Reserved, watchful, sharp under the surface");
        assert_eq!(spec.tags, vec!["kuudere".to_string(), "school".to_string()]);
        assert_eq!(spec.formality, "");
        assert_eq!(spec.speech_patterns, "");
        assert!(spec
            .example_lines
            .iter()
            .any(|l| l.text == "...oh. You're here."));
    }

    /// A V3 card is recorded as V3 and, like every other card, kept verbatim.
    #[test]
    fn a_v3_card_records_its_format_and_keeps_unknown_fields_in_the_raw_json() {
        let db = Database::in_memory().unwrap();
        let raw = r#"{"spec":"chara_card_v3","spec_version":"3.0","data":{"name":"Kaoru","nickname":"Kao","group_only_greetings":[]}}"#;

        let imported = import_sillytavern_card(&db, raw, &CardImport::default()).unwrap();
        assert_eq!(imported.phase.card_format, Some(CardFormat::SillytavernV3));
        // `nickname` has no model field, and is still on disk.
        assert!(imported.phase.card_json.as_deref().unwrap().contains("\"nickname\":\"Kao\""));
    }

    /// A second card for the same character becomes a second phase, not a
    /// second character — the identity that TUs key off must stay stable.
    #[test]
    fn a_second_card_for_the_same_character_becomes_another_phase() {
        let db = Database::in_memory().unwrap();

        let first = import_sillytavern_card(&db, REAL_V2_CARD, &CardImport::default()).unwrap();
        let second = import_sillytavern_card(
            &db,
            REAL_V2_CARD,
            &CardImport {
                phase_key: Some("p3-yandere".to_string()),
                phase_name: Some("Act 3".to_string()),
                ..CardImport::default()
            },
        )
        .unwrap();

        assert_eq!(first.character.id, second.character.id);
        assert!(!second.created_character);
        assert_eq!(list_characters(&db).unwrap().len(), 1);

        let phases = list_phases(&db, &first.character.id).unwrap();
        assert_eq!(phases.len(), 2);
        assert_eq!(phases[1].key, "p3-yandere");
        assert_eq!(phases[1].phase_index, 1);

        // The first phase imported stays the default; a later card does not
        // silently retarget every unbounded segment.
        let character = get_character(&db, &first.character.id).unwrap().unwrap();
        assert_eq!(character.default_phase_id, Some(first.phase.id));
    }

    /// Two cards without explicit phase keys must not collide on the UNIQUE
    /// `(character_id, key)`.
    #[test]
    fn repeated_import_without_an_explicit_phase_key_uniquifies_instead_of_failing() {
        let db = Database::in_memory().unwrap();
        let raw = r#"{"data":{"name":"Miyako"}}"#;

        let a = import_sillytavern_card(&db, raw, &CardImport::default()).unwrap();
        let b = import_sillytavern_card(&db, raw, &CardImport::default()).unwrap();
        assert_eq!(a.phase.key, "default");
        assert_eq!(b.phase.key, "default-2");
    }

    /// A nameless card is refused rather than named by guesswork — unless the
    /// caller supplies a name.
    #[test]
    fn a_nameless_card_is_refused_unless_a_name_is_supplied() {
        let db = Database::in_memory().unwrap();

        let err = import_sillytavern_card(&db, r#"{"data":{}}"#, &CardImport::default());
        assert!(matches!(err, Err(CharacterServiceError::CardHasNoName)));

        let ok = import_sillytavern_card(
            &db,
            r#"{"data":{}}"#,
            &CardImport {
                character_name: Some("Crowd".to_string()),
                ..CardImport::default()
            },
        )
        .unwrap();
        assert_eq!(ok.character.name, "Crowd");
    }

    /// Malformed JSON is an error, not a half-imported character.
    #[test]
    fn malformed_json_is_rejected_and_writes_nothing() {
        let db = Database::in_memory().unwrap();
        assert!(matches!(
            import_sillytavern_card(&db, "{not json", &CardImport::default()),
            Err(CharacterServiceError::InvalidJson(_))
        ));
        assert!(list_characters(&db).unwrap().is_empty());
    }

    /// Importing into a project links the character and points the link at the
    /// imported phase.
    #[test]
    fn importing_with_a_project_links_the_character_to_it() {
        let db = Database::in_memory().unwrap();
        let project_id = insert_test_project(&db);

        let imported = import_sillytavern_card(
            &db,
            REAL_V2_CARD,
            &CardImport {
                project_id: Some(project_id),
                ..CardImport::default()
            },
        )
        .unwrap();

        let links = list_project_characters(&db, &project_id).unwrap();
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].character_id, imported.character.id);
        assert_eq!(links[0].default_phase_id, Some(imported.phase.id));
    }

    // ---------------------------------------------------------
    // Legacy ingest
    // ---------------------------------------------------------

    /// The lossless-ingest gate: every field of the legacy
    /// `CharacterVoiceProfile` lands in the `VoiceSpec` superset, and projects
    /// back down unchanged.
    #[test]
    fn a_legacy_card_round_trips_with_every_voice_profile_field_intact() {
        let db = Database::in_memory().unwrap();
        let project_id = insert_test_project(&db);
        let (tmp, card_path) = legacy_tree("df3a70e9", "Duke");

        let report = ingest_legacy_cards(&db, &project_id, tmp.path()).unwrap();
        assert!(report.ran);
        assert_eq!(report.cards_seen, 1);
        assert_eq!(report.phases_created, 1);
        assert_eq!(report.characters_created, 1);
        assert!(report.unreadable.is_empty());

        let character = get_character_by_key(&db, "ikusa-otome-valkyrie/duke")
            .unwrap()
            .unwrap();
        assert_eq!(character.name, "Duke");
        assert_eq!(character.series.as_deref(), Some("Ikusa Otome Valkyrie"));

        let phases = list_phases(&db, &character.id).unwrap();
        assert_eq!(phases.len(), 1);
        let phase = &phases[0];
        assert_eq!(phase.legacy_file_id.as_deref(), Some("df3a70e9"));
        assert_eq!(phase.card_format, Some(CardFormat::Housecat));
        assert_eq!(phase.example_segment_ids, vec!["seg-a", "seg-b"]);
        // The file itself is kept verbatim alongside the distilled spec.
        assert_eq!(
            phase.card_json.as_deref(),
            Some(fs::read_to_string(&card_path).unwrap().as_str())
        );

        // Every CharacterVoiceProfile field survived, field by field.
        let spec = phase.voice_spec.clone().unwrap();
        assert_eq!(spec.formality, "formal");
        assert_eq!(spec.speech_patterns, "Dry, sarcastic, commanding.");
        assert_eq!(spec.pronouns, "he/him");
        assert_eq!(spec.sentence_endings, "Measured and deliberate.");
        assert_eq!(spec.notes, "Half-human hybrid, guarded.");
        // And the card field that is not part of the profile.
        assert_eq!(
            spec.vocabulary_notes,
            "Never translate 'Valkyrie' as 'shieldmaiden'."
        );

        // Projecting back down to the legacy shape loses nothing either.
        let profile = spec.to_voice_profile();
        assert_eq!(profile.formality, "formal");
        assert_eq!(profile.speech_patterns, "Dry, sarcastic, commanding.");
        assert_eq!(profile.pronouns, "he/him");
        assert_eq!(profile.sentence_endings, "Measured and deliberate.");
        assert_eq!(profile.notes, "Half-human hybrid, guarded.");

        // The character is usable in the project it was ingested for.
        let linked = list_characters_for_project(&db, &project_id).unwrap();
        assert_eq!(linked.len(), 1);
        assert_eq!(linked[0].id, character.id);
        // The only phase became the default, so an unbounded segment attributed
        // to this character has a voice rather than a NULL one.
        assert_eq!(character.default_phase_id, Some(phase.id));
    }

    /// The idempotence gate. Both guards are exercised: the marker stops a
    /// second run outright, and bypassing the marker still imports nothing
    /// because `legacy_file_id` already matches.
    #[test]
    fn running_the_ingest_a_second_time_is_a_no_op() {
        let db = Database::in_memory().unwrap();
        let project_id = insert_test_project(&db);
        let (tmp, _) = legacy_tree("df3a70e9", "Duke");

        let first = ingest_legacy_cards(&db, &project_id, tmp.path()).unwrap();
        assert_eq!(first.phases_created, 1);
        assert!(legacy_ingest_marker(&db, &project_id).unwrap().is_some());

        // Marker guard.
        let second = ingest_legacy_cards(&db, &project_id, tmp.path()).unwrap();
        assert!(!second.ran);
        assert_eq!(second.phases_created, 0);
        assert_eq!(second.cards_seen, 0);

        // Marker bypassed: the legacy_file_id dedupe holds on its own.
        let forced = ingest_legacy_cards_forced(&db, &project_id, tmp.path()).unwrap();
        assert!(forced.ran);
        assert_eq!(forced.cards_seen, 1);
        assert_eq!(forced.phases_created, 0);
        assert_eq!(forced.characters_created, 0);
        assert_eq!(forced.skipped_existing, 1);

        // Nothing multiplied.
        assert_eq!(list_characters(&db).unwrap().len(), 1);
        let character = &list_characters(&db).unwrap()[0];
        assert_eq!(list_phases(&db, &character.id).unwrap().len(), 1);
    }

    /// The ingest copies. It must leave the tree exactly as it found it —
    /// rollback is reverting the binary, which only works if the files are
    /// still there and unchanged.
    #[test]
    fn the_ingest_never_deletes_or_modifies_a_file() {
        let db = Database::in_memory().unwrap();
        let project_id = insert_test_project(&db);
        let (tmp, card_path) = legacy_tree("df3a70e9", "Duke");

        let before = fs::read_to_string(&card_path).unwrap();
        let group_before = fs::read_to_string(card_path.parent().unwrap().join("_group.json")).unwrap();

        ingest_legacy_cards(&db, &project_id, tmp.path()).unwrap();
        ingest_legacy_cards_forced(&db, &project_id, tmp.path()).unwrap();

        assert!(card_path.exists(), "the ingest deleted the card file");
        assert_eq!(fs::read_to_string(&card_path).unwrap(), before);
        assert_eq!(
            fs::read_to_string(card_path.parent().unwrap().join("_group.json")).unwrap(),
            group_before
        );
    }

    /// A card written by an older build serialises `exampleSegmentIds` as the
    /// string `"[]"`. The strict file-card struct rejects that, so a strict
    /// reader would silently ingest nothing at all — which is exactly the shape
    /// of the one card in the real user's project.
    #[test]
    fn a_card_with_a_string_encoded_example_id_list_still_ingests() {
        let db = Database::in_memory().unwrap();
        let project_id = insert_test_project(&db);

        let tmp = TempDir::new().unwrap();
        let dir = tmp.path().join(".housecat").join("characters");
        fs::create_dir_all(&dir).unwrap();
        let raw = r#"{"createdAt":"2026-04-17T01:54:57.279468Z","exampleSegmentIds":"[]","group":"","id":"df3a70e9","name":"Duke","updatedAt":"2026-04-17T01:54:57.279468Z","vocabularyNotes":"","voiceProfile":{"formality":"neutral","notes":"n","pronouns":"he/him","sentenceEndings":"s","speechPatterns":"p"}}"#;
        fs::write(dir.join("duke-df3a70e9.json"), raw).unwrap();

        // The strict struct genuinely cannot read it; this is why the ingest
        // has its own lenient reader.
        assert!(serde_json::from_str::<LegacyCard>(raw).is_err());

        let report = ingest_legacy_cards(&db, &project_id, tmp.path()).unwrap();
        assert_eq!(report.phases_created, 1);
        assert!(report.unreadable.is_empty());

        let character = get_character_by_key(&db, "duke").unwrap().unwrap();
        let phase = &list_phases(&db, &character.id).unwrap()[0];
        assert!(phase.example_segment_ids.is_empty());
        assert_eq!(phase.voice_spec.as_ref().unwrap().pronouns, "he/him");
    }

    /// One bad file is reported, not fatal.
    #[test]
    fn an_unreadable_card_is_reported_and_the_rest_still_ingest() {
        let db = Database::in_memory().unwrap();
        let project_id = insert_test_project(&db);
        let (tmp, _) = legacy_tree("df3a70e9", "Duke");
        let dir = tmp.path().join(".housecat").join("characters");
        fs::write(dir.join("broken.json"), "{ this is not json").unwrap();

        let report = ingest_legacy_cards(&db, &project_id, tmp.path()).unwrap();
        assert_eq!(report.cards_seen, 2);
        assert_eq!(report.phases_created, 1);
        assert_eq!(report.unreadable.len(), 1);
    }

    /// No `.housecat/characters` directory is the ordinary case for most
    /// projects and must not be an error.
    #[test]
    fn a_project_without_a_characters_directory_ingests_nothing_quietly() {
        let db = Database::in_memory().unwrap();
        let project_id = insert_test_project(&db);
        let tmp = TempDir::new().unwrap();

        let report = ingest_legacy_cards(&db, &project_id, tmp.path()).unwrap();
        assert!(report.ran);
        assert_eq!(report.cards_seen, 0);
        // The marker is still written: the one-shot has had its shot.
        assert!(legacy_ingest_marker(&db, &project_id).unwrap().is_some());
    }

    /// The marker is per project, so a second project ingests its own tree.
    #[test]
    fn the_marker_is_scoped_to_one_project() {
        let db = Database::in_memory().unwrap();
        let a = insert_test_project(&db);
        let b = insert_test_project(&db);
        let (tmp_a, _) = legacy_tree("df3a70e9", "Duke");
        let (tmp_b, _) = legacy_tree("aa11bb22", "Aliya");

        assert_eq!(ingest_legacy_cards(&db, &a, tmp_a.path()).unwrap().phases_created, 1);
        assert!(legacy_ingest_marker(&db, &b).unwrap().is_none());
        assert_eq!(ingest_legacy_cards(&db, &b, tmp_b.path()).unwrap().phases_created, 1);
        assert_eq!(list_characters(&db).unwrap().len(), 2);
    }

    // ---------------------------------------------------------
    // Export
    // ---------------------------------------------------------

    /// Ingest then export must put the card back where it came from, with the
    /// same short id, and re-ingesting the export must not duplicate anything.
    #[test]
    fn export_returns_a_legacy_card_to_its_original_path_and_re_ingests_cleanly() {
        let db = Database::in_memory().unwrap();
        let project_id = insert_test_project(&db);
        let (tmp, card_path) = legacy_tree("df3a70e9", "Duke");

        ingest_legacy_cards(&db, &project_id, tmp.path()).unwrap();

        let report = export_characters_to_files(&db, &project_id, tmp.path()).unwrap();
        assert_eq!(report.cards_written.len(), 1);
        assert_eq!(report.cards_written[0], card_path);
        // The group's _group.json already existed and was left alone.
        assert!(report.groups_created.is_empty());

        // The regenerated file is a valid strict legacy card...
        let regenerated = fs::read_to_string(&card_path).unwrap();
        let parsed: LegacyCard = serde_json::from_str(&regenerated).unwrap();
        assert_eq!(parsed.id, "df3a70e9");
        assert_eq!(parsed.name, "Duke");
        assert_eq!(parsed.voice_profile.pronouns, "he/him");
        assert_eq!(
            parsed.vocabulary_notes,
            "Never translate 'Valkyrie' as 'shieldmaiden'."
        );

        // ...and re-ingesting it adds nothing, because the short id is the same.
        let again = ingest_legacy_cards_forced(&db, &project_id, tmp.path()).unwrap();
        assert_eq!(again.phases_created, 0);
        assert_eq!(again.skipped_existing, 1);
    }

    /// Export is deterministic: the same database state produces the same bytes,
    /// so a re-export is an empty git diff.
    #[test]
    fn exporting_twice_produces_identical_bytes() {
        let db = Database::in_memory().unwrap();
        let project_id = insert_test_project(&db);
        let tmp = TempDir::new().unwrap();

        let imported = import_sillytavern_card(
            &db,
            REAL_V2_CARD,
            &CardImport {
                project_id: Some(project_id),
                ..CardImport::default()
            },
        )
        .unwrap();
        let mut character = imported.character.clone();
        character.series = Some("Tokimeki 4".to_string());
        update_character(&db, &character).unwrap();

        let first = export_characters_to_files(&db, &project_id, tmp.path()).unwrap();
        let bytes_a = fs::read_to_string(&first.cards_written[0]).unwrap();
        assert_eq!(first.groups_created.len(), 1);

        let second = export_characters_to_files(&db, &project_id, tmp.path()).unwrap();
        assert_eq!(second.cards_written, first.cards_written);
        // The group metadata was not rewritten the second time.
        assert!(second.groups_created.is_empty());
        assert_eq!(fs::read_to_string(&second.cards_written[0]).unwrap(), bytes_a);
    }

    /// A character with several phases exports one file per phase, distinctly
    /// named so they do not overwrite one another.
    #[test]
    fn a_multi_phase_character_exports_one_file_per_phase() {
        let db = Database::in_memory().unwrap();
        let project_id = insert_test_project(&db);
        let tmp = TempDir::new().unwrap();

        let first = import_sillytavern_card(
            &db,
            REAL_V2_CARD,
            &CardImport {
                project_id: Some(project_id),
                phase_key: Some("p1-shy".to_string()),
                phase_name: Some("Act 1".to_string()),
                ..CardImport::default()
            },
        )
        .unwrap();
        import_sillytavern_card(
            &db,
            REAL_V2_CARD,
            &CardImport {
                character_id: Some(first.character.id),
                project_id: Some(project_id),
                phase_key: Some("p3-yandere".to_string()),
                phase_name: Some("Act 3".to_string()),
                ..CardImport::default()
            },
        )
        .unwrap();

        let report = export_characters_to_files(&db, &project_id, tmp.path()).unwrap();
        assert_eq!(report.cards_written.len(), 2);
        let names: Vec<String> = report
            .cards_written
            .iter()
            .map(|p| p.file_name().unwrap().to_str().unwrap().to_string())
            .collect();
        assert!(names[0] != names[1]);
        assert!(names.iter().all(|n| n.starts_with("miyako-")));
    }

    // ---------------------------------------------------------
    // CRUD, aliases, links
    // ---------------------------------------------------------

    #[test]
    fn character_and_phase_crud_round_trips() {
        let db = Database::in_memory().unwrap();

        let character = create_character(&db, "tokimeki-4/miyako", "Miyako").unwrap();
        assert_eq!(get_character(&db, &character.id).unwrap().unwrap().name, "Miyako");

        let p1 = create_phase(&db, &character.id, "p1-shy", "Act 1", None).unwrap();
        let p3 = create_phase(&db, &character.id, "p3-yandere", "Act 3", None).unwrap();
        assert_eq!(p1.phase_index, 0);
        assert_eq!(p3.phase_index, 1);

        let updated = set_default_phase(&db, &character.id, Some(&p3.id)).unwrap();
        assert_eq!(updated.default_phase_id, Some(p3.id));

        let spec = VoiceSpec {
            formality: "casual".to_string(),
            ..VoiceSpec::default()
        };
        let stored = set_phase_voice_spec(&db, &p3.id, spec).unwrap();
        assert_eq!(stored.voice_spec.unwrap().formality, "casual");

        delete_phase(&db, &p3.id).unwrap();
        assert!(get_phase(&db, &p3.id).unwrap().is_none());
        // Deleting the default phase clears the pointer rather than dangling it.
        assert_eq!(
            get_character(&db, &character.id).unwrap().unwrap().default_phase_id,
            None
        );

        delete_character(&db, &character.id).unwrap();
        assert!(get_character(&db, &character.id).unwrap().is_none());
    }

    /// A default phase must belong to the character it is being set on.
    #[test]
    fn a_phase_of_another_character_cannot_become_the_default() {
        let db = Database::in_memory().unwrap();
        let a = create_character(&db, "a", "A").unwrap();
        let b = create_character(&db, "b", "B").unwrap();
        let b_phase = create_phase(&db, &b.id, "p1", "One", None).unwrap();

        assert!(matches!(
            set_default_phase(&db, &a.id, Some(&b_phase.id)),
            Err(CharacterServiceError::PhaseNotFound(_))
        ));
    }

    #[test]
    fn aliases_resolve_speakers_and_unknown_tags_stay_unresolved() {
        let db = Database::in_memory().unwrap();
        let project_id = insert_test_project(&db);
        let character = create_character(&db, "miyako", "Miyako").unwrap();

        let alias = add_alias(&db, &character.id, Some(project_id), "  MIYAKO ").unwrap();
        assert_eq!(alias.alias_normalized, "miyako");

        let resolved = resolve_speaker(&db, &project_id, "Miyako").unwrap().unwrap();
        assert_eq!(resolved.id, character.id);
        assert!(resolve_speaker(&db, &project_id, "???").unwrap().is_none());

        assert_eq!(list_aliases(&db, &character.id).unwrap().len(), 1);
        assert_eq!(list_aliases_for_project(&db, &project_id).unwrap().len(), 1);

        remove_alias(&db, &alias.id).unwrap();
        assert!(resolve_speaker(&db, &project_id, "Miyako").unwrap().is_none());
    }

    #[test]
    fn project_links_can_be_added_and_removed_without_touching_the_character() {
        let db = Database::in_memory().unwrap();
        let project_id = insert_test_project(&db);
        let character = create_character(&db, "miyako", "Miyako").unwrap();
        let phase = create_phase(&db, &character.id, "p1", "Act 1", None).unwrap();

        link_to_project(&db, &project_id, &character.id, Some(&phase.id)).unwrap();
        assert_eq!(list_characters_for_project(&db, &project_id).unwrap().len(), 1);

        unlink_from_project(&db, &project_id, &character.id).unwrap();
        assert!(list_characters_for_project(&db, &project_id).unwrap().is_empty());
        assert!(get_character(&db, &character.id).unwrap().is_some());
    }

    #[test]
    fn project_link_rejects_a_missing_or_foreign_default_phase_without_replacing_the_old_link() {
        let db = Database::in_memory().unwrap();
        let project_id = insert_test_project(&db);
        let character = create_character(&db, "miyako", "Miyako").unwrap();
        let initial = create_phase(&db, &character.id, "p1", "Act 1", None).unwrap();
        let other = create_character(&db, "ayaka", "Ayaka").unwrap();
        let foreign = create_phase(&db, &other.id, "p1", "Act 1", None).unwrap();

        link_to_project(&db, &project_id, &character.id, Some(&initial.id)).unwrap();

        let missing_character = Uuid::new_v4();
        assert!(matches!(
            link_to_project(&db, &project_id, &missing_character, Some(&initial.id)),
            Err(CharacterServiceError::CharacterNotFound(id)) if id == missing_character
        ));
        let missing = Uuid::new_v4();
        assert!(matches!(
            link_to_project(&db, &project_id, &character.id, Some(&missing)),
            Err(CharacterServiceError::PhaseNotFound(id)) if id == missing
        ));
        assert!(matches!(
            link_to_project(&db, &project_id, &character.id, Some(&foreign.id)),
            Err(CharacterServiceError::PhaseNotFound(id)) if id == foreign.id
        ));

        let link = CharacterRepository::new(&db)
            .get_project_character(&project_id, &character.id)
            .unwrap()
            .unwrap();
        assert_eq!(link.default_phase_id, Some(initial.id));
    }

    #[test]
    fn creating_a_phase_for_an_unknown_character_is_an_error() {
        let db = Database::in_memory().unwrap();
        let missing = Uuid::new_v4();
        assert!(matches!(
            create_phase(&db, &missing, "p1", "One", None),
            Err(CharacterServiceError::CharacterNotFound(_))
        ));
    }

    // ---------------------------------------------------------
    // Helpers
    // ---------------------------------------------------------

    #[test]
    fn slugify_falls_back_rather_than_producing_an_empty_key() {
        assert_eq!(slugify_or("Miyako Amane", "x"), "miyako-amane");
        assert_eq!(slugify_or("Special@#$Chars!", "x"), "special-chars");
        assert_eq!(slugify_or("???", "character"), "character");
        assert_eq!(slugify_or("", "character"), "character");
    }

    /// The export directory hash must not move between runs or the export
    /// churns git every time.
    #[test]
    fn short_hash_is_stable() {
        assert_eq!(short_hash("Ikusa Otome Valkyrie"), short_hash("Ikusa Otome Valkyrie"));
        assert_eq!(short_hash("a").len(), 8);
        assert_ne!(short_hash("a"), short_hash("b"));
    }

    #[test]
    fn loose_string_lists_accept_every_shape_seen_in_the_wild() {
        #[derive(Deserialize)]
        struct Holder {
            #[serde(default)]
            v: LooseStringList,
        }

        let arr: Holder = serde_json::from_str(r#"{"v":["a","b"]}"#).unwrap();
        assert_eq!(arr.v.into_vec(), vec!["a", "b"]);

        let encoded: Holder = serde_json::from_str(r#"{"v":"[\"a\"]"}"#).unwrap();
        assert_eq!(encoded.v.into_vec(), vec!["a"]);

        let empty_encoded: Holder = serde_json::from_str(r#"{"v":"[]"}"#).unwrap();
        assert!(empty_encoded.v.into_vec().is_empty());

        let missing: Holder = serde_json::from_str("{}").unwrap();
        assert!(missing.v.into_vec().is_empty());
    }
}
