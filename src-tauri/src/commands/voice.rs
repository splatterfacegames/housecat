//! Voice commands — phase boundaries, phase materialization, speaker attribution.
//!
//! Every command here is a wrapper: it parses its arguments, calls one function
//! in [`housecat_core::services::voice`] (or one repository method where the
//! service has nothing to add), and maps the error to a string. There is no
//! orchestration in this layer — coordinating repositories is
//! `housecat_core::services`' job, so the desktop shell, the CLI and the MCP
//! tools cannot drift apart.
//!
//! **A phase boundary is never inferred.** [`mark_phase_boundary`] passes an
//! explicit phase and an explicit anchor segment through to the one function in
//! the codebase that writes `character_phase_boundaries`; nothing here derives a
//! boundary from segment text, and nothing here may start to.

use tauri::State;
use uuid::Uuid;

use housecat_core::db::{SegmentRepository, VoiceRepository};
use housecat_core::models::{
    AttributionSource, CharacterAlias, DecidedBy, PhaseSource, UnattributedSpeaker,
};
use housecat_core::services::character as character_service;
use housecat_core::services::voice::{
    self, BoundaryResult, BoundaryStatus, ClearBoundaryResult, MarkPhaseBoundary,
    MaterializeResult, ResolveSpeakersResult,
};

use super::AppState;

// ============================================================
// Argument parsing
// ============================================================

/// Parse a required id, naming the argument in the error so a bad call from the
/// frontend is diagnosable without a stack trace.
fn parse_id(label: &str, value: &str) -> Result<Uuid, String> {
    Uuid::parse_str(value).map_err(|e| format!("Invalid {}: {}", label, e))
}

/// Parse an optional id. An absent value is absent; an unparseable one is an
/// error rather than a silent `None`.
fn parse_optional_id(label: &str, value: Option<&str>) -> Result<Option<Uuid>, String> {
    match value {
        None => Ok(None),
        Some(raw) => parse_id(label, raw).map(Some),
    }
}

/// Who decided a boundary. Defaults to `human`; an unrecognised value is
/// rejected rather than guessed, because this field is the audit trail.
fn parse_decided_by(value: Option<&str>) -> Result<DecidedBy, String> {
    match value {
        None => Ok(DecidedBy::default()),
        Some(raw) => DecidedBy::from_db_str(raw)
            .ok_or_else(|| format!("Invalid decided_by: {} (expected 'human' or 'agent')", raw)),
    }
}

/// How a speaker attribution came about. Defaults to `manual`, since a command
/// invoked from the editor is by definition a human acting.
fn parse_attribution_source(value: Option<&str>) -> Result<AttributionSource, String> {
    match value {
        None => Ok(AttributionSource::Manual),
        Some(raw) => AttributionSource::from_db_str(raw).ok_or_else(|| {
            format!(
                "Invalid speaker source: {} (expected 'parser', 'alias' or 'manual')",
                raw
            )
        }),
    }
}

/// How a phase assignment came about. Defaults to `manual` for the same reason.
fn parse_phase_source(value: Option<&str>) -> Result<PhaseSource, String> {
    match value {
        None => Ok(PhaseSource::Manual),
        Some(raw) => PhaseSource::from_db_str(raw).ok_or_else(|| {
            format!(
                "Invalid phase source: {} (expected 'boundary', 'default' or 'manual')",
                raw
            )
        }),
    }
}

// ============================================================
// Phase boundaries
// ============================================================

/// Mark a phase boundary and re-materialize the affected file.
///
/// The phase and the anchor segment are both mandatory. The returned
/// [`BoundaryResult`] states the exact ordinal range affected, so whoever marked
/// it — human or agent — can report and reverse it.
#[tauri::command]
pub async fn mark_phase_boundary(
    state: State<'_, AppState>,
    project_id: String,
    file_id: String,
    character_id: String,
    phase_id: String,
    from_segment_id: String,
    note: Option<String>,
    decided_by: Option<String>,
) -> Result<BoundaryResult, String> {
    let request = MarkPhaseBoundary {
        project_id: parse_id("project_id", &project_id)?,
        character_id: parse_id("character_id", &character_id)?,
        phase_id: parse_id("phase_id", &phase_id)?,
        file_id: parse_id("file_id", &file_id)?,
        from_segment_id: parse_id("from_segment_id", &from_segment_id)?,
        note,
        decided_by: parse_decided_by(decided_by.as_deref())?,
    };

    voice::mark_phase_boundary(&state.db, &request).map_err(|e| e.to_string())
}

/// Remove a phase boundary and re-materialize the file it was in.
#[tauri::command]
pub async fn clear_phase_boundary(
    state: State<'_, AppState>,
    boundary_id: String,
) -> Result<ClearBoundaryResult, String> {
    let id = parse_id("boundary_id", &boundary_id)?;
    voice::clear_phase_boundary(&state.db, &id).map_err(|e| e.to_string())
}

/// List phase boundaries, each with the health of its anchor.
///
/// With `file_id`, the project's boundaries are narrowed to that one file.
#[tauri::command]
pub async fn list_phase_boundaries(
    state: State<'_, AppState>,
    project_id: String,
    file_id: Option<String>,
) -> Result<Vec<BoundaryStatus>, String> {
    match parse_optional_id("file_id", file_id.as_deref())? {
        Some(file_id) => {
            voice::list_phase_boundaries_for_file(&state.db, &file_id).map_err(|e| e.to_string())
        }
        None => {
            let project_id = parse_id("project_id", &project_id)?;
            voice::list_phase_boundaries(&state.db, &project_id).map_err(|e| e.to_string())
        }
    }
}

/// Re-project stored boundaries onto `segments.phase_id`, for one file or for
/// the whole project.
#[tauri::command]
pub async fn rematerialize_phases(
    state: State<'_, AppState>,
    project_id: String,
    file_id: Option<String>,
) -> Result<MaterializeResult, String> {
    let project_id = parse_id("project_id", &project_id)?;

    match parse_optional_id("file_id", file_id.as_deref())? {
        Some(file_id) => {
            voice::rematerialize_file(&state.db, &project_id, &file_id).map_err(|e| e.to_string())
        }
        None => voice::rematerialize_phases(&state.db, &project_id).map_err(|e| e.to_string()),
    }
}

// ============================================================
// Segment attribution
// ============================================================

/// Attribute one segment to a character, or clear it with a null `speaker_id`.
///
/// `speaker_raw` is never touched: it is the evidence the parser found, and it
/// must survive every resolution, correction and un-resolution.
#[tauri::command]
pub async fn set_segment_speaker(
    state: State<'_, AppState>,
    segment_id: String,
    speaker_id: Option<String>,
    source: Option<String>,
) -> Result<(), String> {
    let segment_id = parse_id("segment_id", &segment_id)?;
    let speaker_id = parse_optional_id("speaker_id", speaker_id.as_deref())?;
    let source = parse_attribution_source(source.as_deref())?;

    SegmentRepository::new(&state.db)
        .set_speaker(&segment_id, speaker_id.as_ref(), Some(source))
        .map_err(|e| e.to_string())
}

/// Set one segment's narrative phase by hand, or clear it with a null
/// `phase_id`.
///
/// A phase written with source `manual` is preserved by later
/// re-materialization passes: a bulk restamp does not overrule a human.
#[tauri::command]
pub async fn set_segment_phase(
    state: State<'_, AppState>,
    segment_id: String,
    phase_id: Option<String>,
    source: Option<String>,
) -> Result<(), String> {
    let segment_id = parse_id("segment_id", &segment_id)?;
    let phase_id = parse_optional_id("phase_id", phase_id.as_deref())?;
    let source = parse_phase_source(source.as_deref())?;

    SegmentRepository::new(&state.db)
        .set_phase(&segment_id, phase_id.as_ref(), Some(source))
        .map_err(|e| e.to_string())
}

/// The work queue: raw speaker tags no alias resolves, with occurrence counts.
///
/// With `file_id`, narrowed to one file.
#[tauri::command]
pub async fn list_unattributed_speakers(
    state: State<'_, AppState>,
    project_id: String,
    file_id: Option<String>,
) -> Result<Vec<UnattributedSpeaker>, String> {
    let repo = VoiceRepository::new(&state.db);

    match parse_optional_id("file_id", file_id.as_deref())? {
        Some(file_id) => repo
            .list_unattributed_speakers_in_file(&file_id)
            .map_err(|e| e.to_string()),
        None => {
            let project_id = parse_id("project_id", &project_id)?;
            repo.list_unattributed_speakers(&project_id)
                .map_err(|e| e.to_string())
        }
    }
}

/// Register a speaker tag that resolves to a character. A null `project_id`
/// makes the alias global.
#[tauri::command]
pub async fn add_character_alias(
    state: State<'_, AppState>,
    character_id: String,
    project_id: Option<String>,
    alias: String,
) -> Result<CharacterAlias, String> {
    let character_id = parse_id("character_id", &character_id)?;
    let project_id = parse_optional_id("project_id", project_id.as_deref())?;

    character_service::add_alias(&state.db, &character_id, project_id, &alias)
        .map_err(|e| e.to_string())
}

/// Stamp `speaker_id` onto every segment whose raw tag an alias resolves.
///
/// A tag nothing matches is left alone and reported in
/// [`ResolveSpeakersResult::unresolved`]; a character is never created from a
/// tag.
#[tauri::command]
pub async fn resolve_speakers(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<ResolveSpeakersResult, String> {
    let project_id = parse_id("project_id", &project_id)?;
    voice::resolve_speakers(&state.db, &project_id).map_err(|e| e.to_string())
}
