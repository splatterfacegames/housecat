//! Desktop adapters for the narrative character and phase library.
//!
//! The business rules remain in `housecat_core::services::character`; these
//! commands only validate IPC input, parse identifiers, and serialize the core
//! models unchanged for the desktop client.

use tauri::State;
use uuid::Uuid;

use crate::models::{Character, CharacterPhase};

use super::AppState;

fn parse_id(id: &str) -> Result<Uuid, String> {
    Uuid::parse_str(id).map_err(|_| format!("Invalid ID: {id}"))
}

fn required_text(value: String, field: &str) -> Result<String, String> {
    let value = value.trim().to_string();
    if value.is_empty() {
        return Err(format!("A narrative character needs a nonblank {field}"));
    }
    Ok(value)
}

#[tauri::command]
pub async fn list_characters(
    state: State<'_, AppState>,
) -> Result<Vec<Character>, String> {
    housecat_core::services::character::list_characters(&state.db).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn list_characters_for_project(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<Character>, String> {
    let project_id = parse_id(&project_id)?;
    housecat_core::services::character::list_characters_for_project(&state.db, &project_id)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn list_character_phases(
    state: State<'_, AppState>,
    character_id: String,
) -> Result<Vec<CharacterPhase>, String> {
    let character_id = parse_id(&character_id)?;
    housecat_core::services::character::list_phases(&state.db, &character_id)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn create_character(
    state: State<'_, AppState>,
    key: String,
    name: String,
) -> Result<Character, String> {
    let key = required_text(key, "key")?;
    let name = required_text(name, "name")?;
    housecat_core::services::character::create_character(&state.db, &key, &name)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn link_character_to_project(
    state: State<'_, AppState>,
    project_id: String,
    character_id: String,
    default_phase_id: Option<String>,
) -> Result<(), String> {
    let project_id = parse_id(&project_id)?;
    let character_id = parse_id(&character_id)?;
    let default_phase_id = default_phase_id
        .as_deref()
        .map(parse_id)
        .transpose()?;

    housecat_core::services::character::link_to_project(
        &state.db,
        &project_id,
        &character_id,
        default_phase_id.as_ref(),
    )
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn create_character_phase(
    state: State<'_, AppState>,
    character_id: String,
    key: String,
    name: String,
    phase_index: Option<i32>,
) -> Result<CharacterPhase, String> {
    let character_id = parse_id(&character_id)?;
    let key = required_text(key, "phase key")?;
    let name = required_text(name, "phase name")?;
    housecat_core::services::character::create_phase(&state.db, &character_id, &key, &name, phase_index)
        .map_err(|error| error.to_string())
}

// ============================================================
// The rest of the voice workflow.
//
// `src/lib/voiceApi.ts` has always invoked these 23 commands, and
// `housecat_core::services::{character, voice}` has always implemented them
// (the CLI and the MCP server call the same functions). They were never
// declared or registered here, so in the desktop app every one of them failed
// with "command not found": no phase boundary could be marked, no speaker
// resolved, no card imported into the voice model. Each wrapper below parses
// ids and calls the service; none of them decides anything.
// ============================================================

use crate::db::{ProjectRepository, SegmentRepository, VoiceRepository};
use crate::models::{
    AttributionSource, CharacterAlias, DecidedBy, PhaseSource, ProjectCharacter,
    UnattributedSpeaker,
};
use housecat_core::services::character::{self as characters, CardImport, ImportedCard};
use housecat_core::services::voice::{
    self as voices, BoundaryResult, BoundaryStatus, ClearBoundaryResult, MarkPhaseBoundary,
    MaterializeResult, ResolveSpeakersResult,
};

fn parse_optional_id(id: Option<String>) -> Result<Option<Uuid>, String> {
    id.as_deref().map(parse_id).transpose()
}

#[tauri::command]
pub async fn get_character(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<Character>, String> {
    characters::get_character(&state.db, &parse_id(&id)?).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn update_character(
    state: State<'_, AppState>,
    character: Character,
) -> Result<(), String> {
    characters::update_character(&state.db, &character).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn delete_character(state: State<'_, AppState>, id: String) -> Result<(), String> {
    characters::delete_character(&state.db, &parse_id(&id)?).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn set_character_default_phase(
    state: State<'_, AppState>,
    character_id: String,
    phase_id: Option<String>,
) -> Result<Character, String> {
    let phase_id = parse_optional_id(phase_id)?;
    characters::set_default_phase(&state.db, &parse_id(&character_id)?, phase_id.as_ref())
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn unlink_character_from_project(
    state: State<'_, AppState>,
    project_id: String,
    character_id: String,
) -> Result<(), String> {
    characters::unlink_from_project(&state.db, &parse_id(&project_id)?, &parse_id(&character_id)?)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn list_project_characters(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<ProjectCharacter>, String> {
    characters::list_project_characters(&state.db, &parse_id(&project_id)?)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn update_character_phase(
    state: State<'_, AppState>,
    phase: CharacterPhase,
) -> Result<(), String> {
    characters::update_phase(&state.db, &phase).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn delete_character_phase(state: State<'_, AppState>, id: String) -> Result<(), String> {
    characters::delete_phase(&state.db, &parse_id(&id)?).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn list_character_aliases(
    state: State<'_, AppState>,
    character_id: String,
) -> Result<Vec<CharacterAlias>, String> {
    characters::list_aliases(&state.db, &parse_id(&character_id)?)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn list_character_aliases_for_project(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<CharacterAlias>, String> {
    characters::list_aliases_for_project(&state.db, &parse_id(&project_id)?)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn add_character_alias(
    state: State<'_, AppState>,
    character_id: String,
    project_id: Option<String>,
    alias: String,
) -> Result<CharacterAlias, String> {
    let alias = alias.trim().to_string();
    if alias.is_empty() {
        return Err("An alias needs a nonblank speaker tag".to_string());
    }
    characters::add_alias(
        &state.db,
        &parse_id(&character_id)?,
        parse_optional_id(project_id)?,
        &alias,
    )
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn remove_character_alias(state: State<'_, AppState>, id: String) -> Result<(), String> {
    characters::remove_alias(&state.db, &parse_id(&id)?).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn list_unattributed_speakers(
    state: State<'_, AppState>,
    project_id: String,
    file_id: Option<String>,
) -> Result<Vec<UnattributedSpeaker>, String> {
    let repo = VoiceRepository::new(&state.db);
    match parse_optional_id(file_id)? {
        Some(file_id) => repo.list_unattributed_speakers_in_file(&file_id),
        None => repo.list_unattributed_speakers(&parse_id(&project_id)?),
    }
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn resolve_speakers(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<ResolveSpeakersResult, String> {
    voices::resolve_speakers(&state.db, &parse_id(&project_id)?).map_err(|error| error.to_string())
}

/// Attribute one segment to a character, or clear it. `speaker_raw`, the tag
/// the parser found, is never touched.
#[tauri::command]
pub async fn set_segment_speaker(
    state: State<'_, AppState>,
    segment_id: String,
    speaker_id: Option<String>,
    source: Option<AttributionSource>,
) -> Result<(), String> {
    let speaker_id = parse_optional_id(speaker_id)?;
    SegmentRepository::new(&state.db)
        .set_speaker(
            &parse_id(&segment_id)?,
            speaker_id.as_ref(),
            Some(source.unwrap_or(AttributionSource::Manual)),
        )
        .map_err(|error| error.to_string())
}

/// Set one segment's phase by hand, or clear it.
#[tauri::command]
pub async fn set_segment_phase(
    state: State<'_, AppState>,
    segment_id: String,
    phase_id: Option<String>,
    source: Option<PhaseSource>,
) -> Result<(), String> {
    let phase_id = parse_optional_id(phase_id)?;
    SegmentRepository::new(&state.db)
        .set_phase(
            &parse_id(&segment_id)?,
            phase_id.as_ref(),
            Some(source.unwrap_or(PhaseSource::Manual)),
        )
        .map_err(|error| error.to_string())
}

/// Mark a phase boundary. The service is the only writer of boundaries and
/// requires an explicit phase and anchor segment; nothing is inferred here.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn mark_phase_boundary(
    state: State<'_, AppState>,
    project_id: String,
    file_id: String,
    character_id: String,
    phase_id: String,
    from_segment_id: String,
    note: Option<String>,
    decided_by: Option<DecidedBy>,
) -> Result<BoundaryResult, String> {
    voices::mark_phase_boundary(
        &state.db,
        &MarkPhaseBoundary {
            project_id: parse_id(&project_id)?,
            character_id: parse_id(&character_id)?,
            phase_id: parse_id(&phase_id)?,
            file_id: parse_id(&file_id)?,
            from_segment_id: parse_id(&from_segment_id)?,
            note: note.filter(|note| !note.trim().is_empty()),
            decided_by: decided_by.unwrap_or(DecidedBy::Human),
        },
    )
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn clear_phase_boundary(
    state: State<'_, AppState>,
    boundary_id: String,
) -> Result<ClearBoundaryResult, String> {
    voices::clear_phase_boundary(&state.db, &parse_id(&boundary_id)?)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn list_phase_boundaries(
    state: State<'_, AppState>,
    project_id: String,
    file_id: Option<String>,
) -> Result<Vec<BoundaryStatus>, String> {
    match parse_optional_id(file_id)? {
        Some(file_id) => voices::list_phase_boundaries_for_file(&state.db, &file_id),
        None => voices::list_phase_boundaries(&state.db, &parse_id(&project_id)?),
    }
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn rematerialize_phases(
    state: State<'_, AppState>,
    project_id: String,
    file_id: Option<String>,
) -> Result<MaterializeResult, String> {
    let project_id = parse_id(&project_id)?;
    match parse_optional_id(file_id)? {
        Some(file_id) => voices::rematerialize_file(&state.db, &project_id, &file_id),
        None => voices::rematerialize_phases(&state.db, &project_id),
    }
    .map_err(|error| error.to_string())
}

/// What a SillyTavern card import produced, in the shape the client expects.
#[derive(Debug, serde::Serialize)]
pub struct ImportedCardResult {
    pub character: Character,
    pub phase: CharacterPhase,
    pub created_character: bool,
}

impl From<ImportedCard> for ImportedCardResult {
    fn from(imported: ImportedCard) -> Self {
        Self {
            character: imported.character,
            phase: imported.phase,
            created_character: imported.created_character,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn card_import(
    character_id: Option<String>,
    character_key: Option<String>,
    character_name: Option<String>,
    phase_key: Option<String>,
    phase_name: Option<String>,
    phase_index: Option<i32>,
    project_id: Option<String>,
    set_as_default_phase: Option<bool>,
) -> Result<CardImport, String> {
    let nonblank = |value: Option<String>| value.filter(|value| !value.trim().is_empty());
    Ok(CardImport {
        character_id: parse_optional_id(character_id)?,
        character_key: nonblank(character_key),
        character_name: nonblank(character_name),
        phase_key: nonblank(phase_key),
        phase_name: nonblank(phase_name),
        phase_index,
        project_id: parse_optional_id(project_id)?,
        set_as_default_phase: set_as_default_phase.unwrap_or(false),
    })
}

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
    let options = card_import(
        character_id,
        character_key,
        character_name,
        phase_key,
        phase_name,
        phase_index,
        project_id,
        set_as_default_phase,
    )?;
    characters::import_sillytavern_card(&state.db, &raw_json, &options)
        .map(ImportedCardResult::from)
        .map_err(|error| error.to_string())
}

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
    let options = card_import(
        character_id,
        character_key,
        character_name,
        phase_key,
        phase_name,
        phase_index,
        project_id,
        set_as_default_phase,
    )?;
    characters::import_sillytavern_file(&state.db, std::path::Path::new(&path), &options)
        .map(ImportedCardResult::from)
        .map_err(|error| error.to_string())
}

/// What `export_characters_to_files` wrote, in the shape the client expects.
#[derive(Debug, serde::Serialize)]
pub struct ExportedCharacters {
    pub cards_written: Vec<String>,
    pub groups_created: Vec<String>,
}

#[tauri::command]
pub async fn export_characters_to_files(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<ExportedCharacters, String> {
    let project_id = parse_id(&project_id)?;
    let project = ProjectRepository::new(&state.db)
        .get_project(&project_id)
        .map_err(|error| error.to_string())?
        .ok_or("Project not found")?;
    let report = characters::export_characters_to_files(&state.db, &project_id, &project.path)
        .map_err(|error| error.to_string())?;
    Ok(ExportedCharacters {
        cards_written: report
            .cards_written
            .iter()
            .map(|path| path.to_string_lossy().to_string())
            .collect(),
        groups_created: report
            .groups_created
            .iter()
            .map(|path| path.to_string_lossy().to_string())
            .collect(),
    })
}

#[cfg(test)]
mod registration_tests {
    /// Every command `src/lib/voiceApi.ts` invokes must be registered in
    /// `main.rs`. For a long time 23 of them were not, and the voice workflow
    /// worked from the CLI and MCP only.
    #[test]
    fn every_command_voice_api_invokes_is_registered() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let api = std::fs::read_to_string(root.join("src/lib/voiceApi.ts")).expect("voiceApi.ts");
        let main = std::fs::read_to_string(root.join("src-tauri/src/main.rs")).expect("main.rs");

        // Command names are the snake_case string literals that follow an
        // `invoke(` call, on the same line or the next.
        let mut invoked = std::collections::BTreeSet::new();
        let mut rest = api.as_str();
        while let Some(at) = rest.find("invoke") {
            rest = &rest[at + "invoke".len()..];
            let Some(open) = rest.find('(') else { break };
            // Only whitespace or a `<Type>` argument may sit before the paren.
            if rest[..open].contains('\n') || rest[..open].contains('=') {
                continue;
            }
            let after = rest[open + 1..].trim_start();
            if let Some(body) = after.strip_prefix('\'') {
                if let Some(end) = body.find('\'') {
                    let name = &body[..end];
                    if !name.is_empty()
                        && name.chars().all(|c| c.is_ascii_lowercase() || c == '_')
                    {
                        invoked.insert(name.to_string());
                    }
                }
            }
        }
        assert!(invoked.len() >= 29, "found only {} commands: {invoked:?}", invoked.len());
        assert!(invoked.contains("mark_phase_boundary"));
        assert!(invoked.contains("export_characters_to_files"));

        let missing: Vec<&String> = invoked
            .iter()
            .filter(|name| !main.contains(&format!("housecat_lib::commands::{name},")))
            .collect();
        assert!(
            missing.is_empty(),
            "voiceApi.ts invokes commands main.rs does not register: {missing:?}"
        );
    }
}
