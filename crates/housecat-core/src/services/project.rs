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

/// Whether a stored project folder is the folder asked for. A stored path
/// that is relative (older projects have them) says nothing about where it
/// is: resolving it against this process's working directory would compare
/// it with an accident, so it is never the same folder.
fn same_folder(stored: &Path, asked: &Path) -> bool {
    if !stored.is_absolute() {
        return false;
    }
    let canonical = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    canonical(stored) == canonical(asked)
}

/// The project whose folder is `folder`, if exactly one is. Older builds
/// allowed several projects in one folder; then the folder does not say which
/// is meant, and this is `None`.
pub fn find_by_folder(db: &Database, folder: &Path) -> Result<Option<Project>, ProjectError> {
    let mut in_folder = ProjectRepository::new(db)
        .list_projects()?
        .into_iter()
        .filter(|project| same_folder(&project.path, folder));
    Ok(match (in_folder.next(), in_folder.next()) {
        (Some(project), None) => Some(project),
        _ => None,
    })
}

/// The nearest ancestor of `path` that exists, which is where creating it
/// would start.
fn nearest_existing(path: &Path) -> Option<&Path> {
    path.ancestors().find(|ancestor| ancestor.exists())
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
    let mut in_folder: Vec<Project> = repo
        .list_projects()?
        .into_iter()
        .filter(|project| same_folder(&project.path, &path))
        .collect();
    // The exact project first: several projects may share a folder (older
    // builds allowed it), and the one asked for may not be the first.
    if let Some(index) = in_folder.iter().position(|project| {
        project.name == name
            && project.source_lang == source_lang
            && project.target_lang == target_lang
    }) {
        return Ok(CreatedProject { project: in_folder.swap_remove(index), created: false });
    }
    if let Some(existing) = in_folder.into_iter().next() {
        return Err(ProjectError::FolderTaken {
            path,
            id: existing.id,
            name: existing.name,
            source_lang: existing.source_lang.to_string(),
            target_lang: existing.target_lang.to_string(),
        });
    }
    // What creating the folder would trip over, checked without creating
    // it: the path, or the nearest thing above it that exists, is a file.
    if let Some(existing) = nearest_existing(&path) {
        if !existing.is_dir() {
            return Err(ProjectError::NotAFolder(existing.to_path_buf()));
        }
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
