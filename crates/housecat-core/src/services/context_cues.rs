//! Game & media context cues per segment (journey H-34).
//!
//! Reads and updates visual/screenshot, audio/voice-clip, scene reference,
//! speaker pose/expression, UI region, and context notes metadata on a segment
//! (`segments.metadata.properties`), and resolves relative attachment paths
//! safely inside the project root (refusing `..` traversal or escapes).

use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use crate::db::{Database, DbError, ProjectRepository, SegmentRepository};
use crate::models::Segment;

pub const CUE_SCREENSHOT: &str = "housecat:cue_screenshot";
pub const CUE_AUDIO: &str = "housecat:cue_audio";
pub const CUE_SCENE_REF: &str = "housecat:cue_scene_ref";
pub const CUE_SPEAKER_POSE: &str = "housecat:cue_speaker_pose";
pub const CUE_UI_REGION: &str = "housecat:cue_ui_region";
pub const CUE_NOTES: &str = "housecat:cue_notes";

#[derive(Debug, Error)]
pub enum ContextCueError {
    #[error("database error: {0}")]
    Database(#[from] DbError),
    #[error("segment {0} not found")]
    SegmentNotFound(Uuid),
    #[error("project {0} not found")]
    ProjectNotFound(Uuid),
    #[error("attachment path {0:?} escapes the project folder")]
    PathEscape(String),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, ContextCueError>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttachmentRef {
    /// Raw cue path stored on the segment (typically relative to project root).
    pub raw: String,
    /// Resolved absolute path inside the project root, when safe.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolved_path: Option<String>,
    /// Whether the attachment file currently exists on disk.
    pub exists_on_disk: bool,
    /// Set when the raw path attempted traversal outside the project folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SegmentContextCues {
    pub segment_id: Uuid,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screenshot: Option<AttachmentRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio: Option<AttachmentRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scene_ref: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speaker_pose: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ui_region: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ContextCuePatch {
    pub screenshot: Option<String>,
    pub audio: Option<String>,
    pub scene_ref: Option<String>,
    pub speaker_pose: Option<String>,
    pub ui_region: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextCueUpdateReport {
    pub cues: SegmentContextCues,
    pub changed: bool,
}

fn first_prop(seg: &Segment, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(val) = seg.metadata.properties.get(*key) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn validate_safe_relative(raw: &str) -> std::result::Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("empty attachment path".into());
    }
    let candidate = Path::new(trimmed);
    if candidate.is_absolute() {
        return Err("absolute paths are not allowed; use a path relative to the project folder".into());
    }
    let mut clean = PathBuf::new();
    for comp in candidate.components() {
        match comp {
            Component::Normal(p) => clean.push(p),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("path {trimmed:?} escapes the project root"));
            }
        }
    }
    Ok(clean)
}

fn resolve_attachment(project_root: &Path, raw: String) -> AttachmentRef {
    match validate_safe_relative(&raw) {
        Ok(rel) => {
            let joined = project_root.join(&rel);
            let exists = joined.is_file();
            AttachmentRef {
                raw,
                resolved_path: Some(joined.display().to_string()),
                exists_on_disk: exists,
                warning: None,
            }
        }
        Err(msg) => AttachmentRef {
            raw,
            resolved_path: None,
            exists_on_disk: false,
            warning: Some(msg),
        },
    }
}

/// Read all game/media context cues for `segment_id`, extracting both HouseCat
/// native `housecat:cue_*` keys and common parser-imported keys (CSV/JSON/XLIFF/VTT).
pub fn get_segment_context_cues(db: &Database, segment_id: Uuid) -> Result<SegmentContextCues> {
    let seg = SegmentRepository::new(db)
        .get_segment(&segment_id)?
        .ok_or(ContextCueError::SegmentNotFound(segment_id))?;
    let project = ProjectRepository::new(db)
        .get_project(&seg.project_id)?
        .ok_or(ContextCueError::ProjectNotFound(seg.project_id))?;

    Ok(build_cues(&project.path, &seg))
}

fn build_cues(project_root: &Path, seg: &Segment) -> SegmentContextCues {
    let screenshot = first_prop(
        seg,
        &[CUE_SCREENSHOT, "screenshot", "context_image", "image", "img"],
    )
    .map(|raw| resolve_attachment(project_root, raw));
    let audio = first_prop(
        seg,
        &[CUE_AUDIO, "audio", "voice_clip", "vo_file", "vo", "sound"],
    )
    .map(|raw| resolve_attachment(project_root, raw));
    let scene_ref = first_prop(
        seg,
        &[CUE_SCENE_REF, "scene_ref", "scene", "location", "context_scene"],
    )
    .or_else(|| seg.metadata.context_group.clone());
    let speaker_pose = first_prop(
        seg,
        &[CUE_SPEAKER_POSE, "speaker_pose", "pose", "expression", "portrait"],
    );
    let ui_region = first_prop(
        seg,
        &[CUE_UI_REGION, "ui_region", "screen", "hud", "ui_slot"],
    );
    let notes = first_prop(seg, &[CUE_NOTES, "cue_notes", "context_notes"]);

    SegmentContextCues {
        segment_id: seg.id,
        screenshot,
        audio,
        scene_ref,
        speaker_pose,
        ui_region,
        notes,
    }
}

/// Set or clear context cue properties on a segment. Empty string clears a cue.
pub fn set_segment_context_cues(
    db: &Database,
    segment_id: Uuid,
    patch: &ContextCuePatch,
    dry_run: bool,
) -> Result<ContextCueUpdateReport> {
    let mut seg = SegmentRepository::new(db)
        .get_segment(&segment_id)?
        .ok_or(ContextCueError::SegmentNotFound(segment_id))?;
    let project = ProjectRepository::new(db)
        .get_project(&seg.project_id)?
        .ok_or(ContextCueError::ProjectNotFound(seg.project_id))?;

    // Validate attachment paths before mutating anything (and in dry_run).
    for val in [&patch.screenshot, &patch.audio].into_iter().flatten() {
        if !val.trim().is_empty() {
            validate_safe_relative(val)
                .map_err(|_| ContextCueError::PathEscape(val.clone()))?;
        }
    }

    let mut changed = false;
    let updates: [(&str, &Option<String>); 6] = [
        (CUE_SCREENSHOT, &patch.screenshot),
        (CUE_AUDIO, &patch.audio),
        (CUE_SCENE_REF, &patch.scene_ref),
        (CUE_SPEAKER_POSE, &patch.speaker_pose),
        (CUE_UI_REGION, &patch.ui_region),
        (CUE_NOTES, &patch.notes),
    ];

    for (key, maybe_val) in updates {
        let Some(val) = maybe_val else { continue };
        let trimmed = val.trim();
        if trimmed.is_empty() {
            if seg.metadata.properties.remove(key).is_some() {
                changed = true;
            }
        } else if seg.metadata.properties.get(key).map(String::as_str) != Some(trimmed) {
            seg.metadata
                .properties
                .insert(key.to_string(), trimmed.to_string());
            changed = true;
        }
    }

    if changed && !dry_run {
        let conn = db.get()?;
        let metadata_json = serde_json::to_string(&seg.metadata)?;
        conn.execute(
            "UPDATE segments SET metadata = ?2, modified_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = ?1",
            rusqlite::params![seg.id.to_string(), metadata_json],
        )
        .map_err(DbError::from)?;
    }

    let cues = build_cues(&project.path, &seg);
    Ok(ContextCueUpdateReport {
        cues,
        changed: changed && !dry_run,
    })
}
