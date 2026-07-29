//! Character commands — characters, phases, aliases, project links, card
//! import and export.
//!
//! Wrappers over [`housecat_core::services::character`]. Each command parses its
//! arguments, calls one service function and maps the error; the service owns
//! every decision, so the desktop shell and the headless binary behave
//! identically.
//!
//! The database is the authoritative store for characters (locked decision 1 of
//! `MILESTONE-B-PLAN.md`). `.housecat/characters/` is an import/export format:
//! [`ingest_legacy_cards`] copies it in — idempotently, marker-guarded, never
//! deleting a file — and [`export_characters_to_files`] regenerates it on
//! demand.

use std::path::PathBuf;

use serde::Serialize;
use tauri::State;
use uuid::Uuid;

use housecat_core::db::ProjectRepository;
use housecat_core::models::{
    Character, CharacterAlias, CharacterPhase, ProjectCharacter, VoiceSpec,
};
use housecat_core::services::character::{self as service, CardImport};

use super::AppState;

// ============================================================
// Argument parsing
// ============================================================

fn parse_id(label: &str, value: &str) -> Result<Uuid, String> {
    Uuid::parse_str(value).map_err(|e| format!("Invalid {}: {}", label, e))
}

fn parse_optional_id(label: &str, value: Option<&str>) -> Result<Option<Uuid>, String> {
    match value {
        None => Ok(None),
        Some(raw) => parse_id(label, raw).map(Some),
    }
}

/// The on-disk root of a project, which is what the legacy card tree hangs off.
pub(super) fn project_path(state: &AppState, project_id: &Uuid) -> Result<PathBuf, String> {
    let project = ProjectRepository::new(&state.db)
        .get_project(project_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("Project not found: {}", project_id))?;
    Ok(PathBuf::from(project.path))
}

// ============================================================
// Serializable results
// ============================================================
//
// The service's result types are plain Rust structs with no `Serialize`, so the
// IPC boundary gets its own shapes. These are projections, not decisions.

/// What a card import produced.
#[derive(Debug, Clone, Serialize)]
pub struct ImportedCardResult {
    /// The character the card landed on.
    pub character: Character,
    /// The phase the card became.
    pub phase: CharacterPhase,
    /// Whether the character was created rather than reused.
    pub created_character: bool,
}

/// A legacy card file that could not be read or parsed.
#[derive(Debug, Clone, Serialize)]
pub struct UnreadableCard {
    /// Path of the offending file.
    pub path: String,
    /// Why it could not be ingested.
    pub error: String,
}

/// What a legacy ingest did.
#[derive(Debug, Clone, Serialize)]
pub struct LegacyIngestResult {
    /// False when the marker was already present and nothing was attempted.
    pub ran: bool,
    /// Card files found on disk.
    pub cards_seen: usize,
    /// Characters created; existing ones were reused.
    pub characters_created: usize,
    /// Phases created, one per newly ingested card.
    pub phases_created: usize,
    /// Cards already in the database, matched by their short id.
    pub skipped_existing: usize,
    /// Files that could not be read. A bad file is reported, not fatal.
    pub unreadable: Vec<UnreadableCard>,
}

impl From<service::LegacyIngest> for LegacyIngestResult {
    fn from(report: service::LegacyIngest) -> Self {
        Self {
            ran: report.ran,
            cards_seen: report.cards_seen,
            characters_created: report.characters_created,
            phases_created: report.phases_created,
            skipped_existing: report.skipped_existing,
            unreadable: report
                .unreadable
                .into_iter()
                .map(|(path, error)| UnreadableCard {
                    path: path.to_string_lossy().to_string(),
                    error,
                })
                .collect(),
        }
    }
}

/// What an export wrote.
#[derive(Debug, Clone, Serialize)]
pub struct ExportCharactersResult {
    /// Card files written, one per phase.
    pub cards_written: Vec<String>,
    /// `_group.json` files created. Existing ones were left alone.
    pub groups_created: Vec<String>,
}

impl From<service::ExportReport> for ExportCharactersResult {
    fn from(report: service::ExportReport) -> Self {
        let render = |paths: Vec<PathBuf>| {
            paths
                .into_iter()
                .map(|p| p.to_string_lossy().to_string())
                .collect()
        };
        Self {
            cards_written: render(report.cards_written),
            groups_created: render(report.groups_created),
        }
    }
}

// ============================================================
// Character CRUD
// ============================================================

/// Create a character. `key` is the portable slug translation units carry in
/// `voice_character_key`, and it is UNIQUE.
#[tauri::command]
pub async fn create_character(
    state: State<'_, AppState>,
    key: String,
    name: String,
) -> Result<Character, String> {
    service::create_character(&state.db, &key, &name).map_err(|e| e.to_string())
}

/// Get a character by id.
#[tauri::command]
pub async fn get_character(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<Character>, String> {
    let id = parse_id("id", &id)?;
    service::get_character(&state.db, &id).map_err(|e| e.to_string())
}

/// Get a character by its portable key.
#[tauri::command]
pub async fn get_character_by_key(
    state: State<'_, AppState>,
    key: String,
) -> Result<Option<Character>, String> {
    service::get_character_by_key(&state.db, &key).map_err(|e| e.to_string())
}

/// List every character in the library. Characters are library-global so a
/// voice stays reusable in a sequel.
#[tauri::command]
pub async fn list_characters(state: State<'_, AppState>) -> Result<Vec<Character>, String> {
    service::list_characters(&state.db).map_err(|e| e.to_string())
}

/// List the characters linked into a project.
#[tauri::command]
pub async fn list_characters_for_project(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<Character>, String> {
    let project_id = parse_id("project_id", &project_id)?;
    service::list_characters_for_project(&state.db, &project_id).map_err(|e| e.to_string())
}

/// Persist an edited character.
#[tauri::command]
pub async fn update_character(
    state: State<'_, AppState>,
    character: Character,
) -> Result<(), String> {
    service::update_character(&state.db, &character).map_err(|e| e.to_string())
}

/// Delete a character. Phases, aliases, project links and phase boundaries
/// cascade; affected segments lose their speaker rather than keeping a dangling
/// one.
#[tauri::command]
pub async fn delete_character(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let id = parse_id("id", &id)?;
    service::delete_character(&state.db, &id).map_err(|e| e.to_string())
}

/// Set (or clear) the phase that applies when no boundary covers a segment.
#[tauri::command]
pub async fn set_character_default_phase(
    state: State<'_, AppState>,
    character_id: String,
    phase_id: Option<String>,
) -> Result<Character, String> {
    let character_id = parse_id("character_id", &character_id)?;
    let phase_id = parse_optional_id("phase_id", phase_id.as_deref())?;
    service::set_default_phase(&state.db, &character_id, phase_id.as_ref())
        .map_err(|e| e.to_string())
}

// ============================================================
// Phase CRUD
// ============================================================

/// Create a phase for a character. `phase_index` defaults to the number of
/// phases already present.
#[tauri::command]
pub async fn create_character_phase(
    state: State<'_, AppState>,
    character_id: String,
    key: String,
    name: String,
    phase_index: Option<i32>,
) -> Result<CharacterPhase, String> {
    let character_id = parse_id("character_id", &character_id)?;
    service::create_phase(&state.db, &character_id, &key, &name, phase_index)
        .map_err(|e| e.to_string())
}

/// Persist an edited phase. `card_json` is written back verbatim.
#[tauri::command]
pub async fn update_character_phase(
    state: State<'_, AppState>,
    phase: CharacterPhase,
) -> Result<(), String> {
    service::update_phase(&state.db, &phase).map_err(|e| e.to_string())
}

/// Replace a phase's distilled voice spec, leaving the imported card untouched.
#[tauri::command]
pub async fn set_character_phase_voice_spec(
    state: State<'_, AppState>,
    phase_id: String,
    voice_spec: VoiceSpec,
) -> Result<CharacterPhase, String> {
    let phase_id = parse_id("phase_id", &phase_id)?;
    service::set_phase_voice_spec(&state.db, &phase_id, voice_spec).map_err(|e| e.to_string())
}

/// Delete a phase.
#[tauri::command]
pub async fn delete_character_phase(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let id = parse_id("id", &id)?;
    service::delete_phase(&state.db, &id).map_err(|e| e.to_string())
}

/// Get a phase by id.
#[tauri::command]
pub async fn get_character_phase(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<CharacterPhase>, String> {
    let id = parse_id("id", &id)?;
    service::get_phase(&state.db, &id).map_err(|e| e.to_string())
}

/// List a character's phases in narrative order.
#[tauri::command]
pub async fn list_character_phases(
    state: State<'_, AppState>,
    character_id: String,
) -> Result<Vec<CharacterPhase>, String> {
    let character_id = parse_id("character_id", &character_id)?;
    service::list_phases(&state.db, &character_id).map_err(|e| e.to_string())
}

// ============================================================
// Aliases
// ============================================================
//
// `add_character_alias` lives in `commands::voice`, beside the resolution pass
// it feeds.

/// List every alias of a character.
#[tauri::command]
pub async fn list_character_aliases(
    state: State<'_, AppState>,
    character_id: String,
) -> Result<Vec<CharacterAlias>, String> {
    let character_id = parse_id("character_id", &character_id)?;
    service::list_aliases(&state.db, &character_id).map_err(|e| e.to_string())
}

/// List the aliases in force in a project: its own plus every global one.
#[tauri::command]
pub async fn list_character_aliases_for_project(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<CharacterAlias>, String> {
    let project_id = parse_id("project_id", &project_id)?;
    service::list_aliases_for_project(&state.db, &project_id).map_err(|e| e.to_string())
}

/// Remove an alias by id.
#[tauri::command]
pub async fn remove_character_alias(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let id = parse_id("id", &id)?;
    service::remove_alias(&state.db, &id).map_err(|e| e.to_string())
}

/// Resolve a raw speaker tag to a character. An unknown tag yields null —
/// work-queue material, never a guess.
#[tauri::command]
pub async fn resolve_speaker(
    state: State<'_, AppState>,
    project_id: String,
    speaker_raw: String,
) -> Result<Option<Character>, String> {
    let project_id = parse_id("project_id", &project_id)?;
    service::resolve_speaker(&state.db, &project_id, &speaker_raw).map_err(|e| e.to_string())
}

// ============================================================
// Project links
// ============================================================

/// Link a character into a project. Re-linking updates the project-specific
/// default phase rather than failing.
#[tauri::command]
pub async fn link_character_to_project(
    state: State<'_, AppState>,
    project_id: String,
    character_id: String,
    default_phase_id: Option<String>,
) -> Result<(), String> {
    let project_id = parse_id("project_id", &project_id)?;
    let character_id = parse_id("character_id", &character_id)?;
    let default_phase_id = parse_optional_id("default_phase_id", default_phase_id.as_deref())?;

    service::link_to_project(
        &state.db,
        &project_id,
        &character_id,
        default_phase_id.as_ref(),
    )
    .map_err(|e| e.to_string())
}

/// Unlink a character from a project. The character survives — it is
/// library-global.
#[tauri::command]
pub async fn unlink_character_from_project(
    state: State<'_, AppState>,
    project_id: String,
    character_id: String,
) -> Result<(), String> {
    let project_id = parse_id("project_id", &project_id)?;
    let character_id = parse_id("character_id", &character_id)?;
    service::unlink_from_project(&state.db, &project_id, &character_id).map_err(|e| e.to_string())
}

/// List every character link in a project, with its project-specific default
/// phase.
#[tauri::command]
pub async fn list_project_characters(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<ProjectCharacter>, String> {
    let project_id = parse_id("project_id", &project_id)?;
    service::list_project_characters(&state.db, &project_id).map_err(|e| e.to_string())
}

// ============================================================
// Card import / export
// ============================================================

/// Assemble the service's import options from the flat IPC arguments.
#[allow(clippy::too_many_arguments)]
fn card_import_opts(
    character_id: Option<String>,
    character_key: Option<String>,
    character_name: Option<String>,
    phase_key: Option<String>,
    phase_name: Option<String>,
    phase_index: Option<i32>,
    project_id: Option<String>,
    set_as_default_phase: Option<bool>,
) -> Result<CardImport, String> {
    Ok(CardImport {
        character_id: parse_optional_id("character_id", character_id.as_deref())?,
        character_key,
        character_name,
        phase_key,
        phase_name,
        phase_index,
        project_id: parse_optional_id("project_id", project_id.as_deref())?,
        set_as_default_phase: set_as_default_phase.unwrap_or(false),
    })
}

/// Import a SillyTavern character card from its JSON text.
///
/// The raw JSON is stored verbatim on the phase, so an import can always be
/// re-distilled or exported unchanged.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn import_sillytavern_card(
    state: State<'_, AppState>,
    raw_json: String,
    character_id: Option<String>,
    character_key: Option<String>,
    character_name: Option<String>,
    phase_key: Option<String>,
    phase_name: Option<String>,
    phase_index: Option<i32>,
    project_id: Option<String>,
    set_as_default_phase: Option<bool>,
) -> Result<ImportedCardResult, String> {
    let opts = card_import_opts(
        character_id,
        character_key,
        character_name,
        phase_key,
        phase_name,
        phase_index,
        project_id,
        set_as_default_phase,
    )?;

    let imported = service::import_sillytavern_card(&state.db, &raw_json, &opts)
        .map_err(|e| e.to_string())?;

    Ok(ImportedCardResult {
        character: imported.character,
        phase: imported.phase,
        created_character: imported.created_character,
    })
}

/// Import a SillyTavern card from a `.json` file on disk. The file is read,
/// never modified.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn import_sillytavern_card_file(
    state: State<'_, AppState>,
    path: String,
    character_id: Option<String>,
    character_key: Option<String>,
    character_name: Option<String>,
    phase_key: Option<String>,
    phase_name: Option<String>,
    phase_index: Option<i32>,
    project_id: Option<String>,
    set_as_default_phase: Option<bool>,
) -> Result<ImportedCardResult, String> {
    let opts = card_import_opts(
        character_id,
        character_key,
        character_name,
        phase_key,
        phase_name,
        phase_index,
        project_id,
        set_as_default_phase,
    )?;

    let imported = service::import_sillytavern_file(&state.db, &PathBuf::from(path), &opts)
        .map_err(|e| e.to_string())?;

    Ok(ImportedCardResult {
        character: imported.character,
        phase: imported.phase,
        created_character: imported.created_character,
    })
}

/// Copy the project's `.housecat/characters/` card files into the database.
///
/// Marker-guarded, so an ordinary call is a no-op after the first for a given
/// project; `force` bypasses the marker and relies on the `legacy_file_id`
/// dedupe, for cards added to the tree afterwards. **Nothing on disk is deleted
/// or modified** on either path.
#[tauri::command]
pub async fn ingest_legacy_cards(
    state: State<'_, AppState>,
    project_id: String,
    force: Option<bool>,
) -> Result<LegacyIngestResult, String> {
    let project_id = parse_id("project_id", &project_id)?;
    let path = project_path(&state, &project_id)?;

    let report = if force.unwrap_or(false) {
        service::ingest_legacy_cards_forced(&state.db, &project_id, &path)
    } else {
        service::ingest_legacy_cards(&state.db, &project_id, &path)
    }
    .map_err(|e| e.to_string())?;

    Ok(report.into())
}

/// Whether the one-shot legacy ingest has already run for a project, and when.
#[tauri::command]
pub async fn legacy_ingest_marker(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Option<String>, String> {
    let project_id = parse_id("project_id", &project_id)?;
    service::legacy_ingest_marker(&state.db, &project_id).map_err(|e| e.to_string())
}

/// Write every character linked to the project back out to
/// `.housecat/characters/` as committable card files.
///
/// Deterministic, so re-exporting unchanged data produces an unchanged tree and
/// no git churn. It never deletes.
#[tauri::command]
pub async fn export_characters_to_files(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<ExportCharactersResult, String> {
    let project_id = parse_id("project_id", &project_id)?;
    let path = project_path(&state, &project_id)?;

    let report = service::export_characters_to_files(&state.db, &project_id, &path)
        .map_err(|e| e.to_string())?;

    Ok(report.into())
}
