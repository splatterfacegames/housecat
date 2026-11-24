//! Creating a project and counting what is in it.
//!
//! Both used to be written out in each front end: the desktop command, the
//! CLI subcommand and the MCP tool each created the folder, initialised git
//! and inserted the row, and the MCP tool counted statistics itself. They
//! call this now.

use std::path::{Path, PathBuf};

use serde::Serialize;
use uuid::Uuid;

use crate::core::segmentation::word_count;
use crate::db::{Commit, Database, DbError, ProjectRepository, SegmentRepository};
use crate::git::GitRepo;
use crate::models::{LanguageCode, Project, SegmentStatus};

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error(transparent)]
    Database(#[from] DbError),
    #[error("Project not found")]
    NotFound,
    #[error("Failed to create project directory: {0}")]
    CreateDirectory(#[source] std::io::Error),
    #[error("Failed to initialize git repository: {0}")]
    GitInit(String),
    /// The folder already belongs to a project with another name or
    /// language pair.
    #[error(
        "{path} is already the folder of project `{name}` ({source_lang} to {target_lang}, id {id})"
    )]
    FolderTaken {
        path: PathBuf,
        id: Uuid,
        name: String,
        source_lang: String,
        target_lang: String,
    },
    /// The path exists and is not a folder.
    #[error("{0} exists and is not a folder")]
    NotAFolder(PathBuf),
}

/// What [`create_project_with`] did, or would do.
#[derive(Debug, Clone)]
pub struct CreatedProject {
    pub project: Project,
    /// `false` when a project with this name, language pair and folder was
    /// already there and is the one returned.
    pub created: bool,
}

/// Create a project: make its folder if it is missing, make the folder a git
/// repository if it is not one, and insert the row. What the desktop app has
/// always done; it always creates a new project.
pub fn create_project(
    db: &Database,
    name: String,
    source_lang: LanguageCode,
    target_lang: LanguageCode,
    path: PathBuf,
) -> Result<Project, ProjectError> {
    if !path.exists() {
        std::fs::create_dir_all(&path).map_err(ProjectError::CreateDirectory)?;
    }
    if !GitRepo::is_repo(&path) {
        GitRepo::init(&path).map_err(|error| ProjectError::GitInit(error.to_string()))?;
    }
    let project = Project::new(name, source_lang, target_lang, path);
    ProjectRepository::new(db).create_project(&project)?;
    Ok(project)
}

fn same_folder(a: &Path, b: &Path) -> bool {
    let canonical = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    canonical(a) == canonical(b)
}

/// Create a project unless it is already there, kept or previewed.
///
/// A project with the same folder, name and language pair is returned as it
/// is (`created: false`), so the call is safe to repeat. A folder that
/// belongs to a project with a different name or pair is refused
/// ([`ProjectError::FolderTaken`]). With [`Commit::RollBack`] the same checks
/// run and nothing is written: no folder, no repository, no row; the project
/// returned is the one that would be created.
pub fn create_project_with(
    db: &Database,
    name: String,
    source_lang: LanguageCode,
    target_lang: LanguageCode,
    path: PathBuf,
    commit: Commit,
) -> Result<CreatedProject, ProjectError> {
    let repo = ProjectRepository::new(db);
    if let Some(existing) =
        repo.list_projects()?.into_iter().find(|project| same_folder(&project.path, &path))
    {
        if existing.name == name
            && existing.source_lang == source_lang
            && existing.target_lang == target_lang
        {
            return Ok(CreatedProject { project: existing, created: false });
        }
        return Err(ProjectError::FolderTaken {
            path,
            id: existing.id,
            name: existing.name,
            source_lang: existing.source_lang.to_string(),
            target_lang: existing.target_lang.to_string(),
        });
    }
    if path.exists() && !path.is_dir() {
        return Err(ProjectError::NotAFolder(path));
    }
    if commit.is_preview() {
        let project = Project::new(name, source_lang, target_lang, path);
        return Ok(CreatedProject { project, created: true });
    }
    let project = create_project(db, name, source_lang, target_lang, path)?;
    Ok(CreatedProject { project, created: true })
}

/// A project's segment counts, read live from its segments.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProjectStatistics {
    pub total_segments: u32,
    /// Segments whose target is present. Presence, not text: a deliberately
    /// empty translation counts.
    pub translated: u32,
    pub approved: u32,
    pub draft: u32,
    pub reviewed: u32,
    pub locked: u32,
    pub total_source_words: u32,
    pub translated_source_words: u32,
    /// `translated` as a percentage of `total_segments`.
    pub segment_progress: f32,
}

pub fn project_statistics(
    db: &Database,
    project_id: Uuid,
) -> Result<ProjectStatistics, ProjectError> {
    ProjectRepository::new(db).get_project(&project_id)?.ok_or(ProjectError::NotFound)?;
    let segments = SegmentRepository::new(db).list_segments_by_project(&project_id)?;

    let total = segments.len() as u32;
    let translated = segments.iter().filter(|segment| segment.target_present).count() as u32;
    let count_status = |status: SegmentStatus| {
        segments.iter().filter(|segment| segment.status == status).count() as u32
    };
    Ok(ProjectStatistics {
        total_segments: total,
        translated,
        approved: count_status(SegmentStatus::Approved),
        draft: count_status(SegmentStatus::Draft),
        reviewed: count_status(SegmentStatus::Reviewed),
        locked: segments.iter().filter(|segment| segment.locked).count() as u32,
        total_source_words: segments.iter().map(|segment| word_count(&segment.source) as u32).sum(),
        translated_source_words: segments
            .iter()
            .filter(|segment| segment.target_present)
            .map(|segment| word_count(&segment.source) as u32)
            .sum(),
        segment_progress: if total > 0 { (translated as f32 / total as f32) * 100.0 } else { 0.0 },
    })
}
