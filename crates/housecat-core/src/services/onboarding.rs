//! Starting a project the way the first-run walkthrough does (H-01, H-02):
//! create it, link the translator's master memory for lookup only, give the
//! job its own project memory, and save a first checkpoint. Each step is
//! skipped when it is already done, so starting the same project again
//! changes nothing.

use std::path::PathBuf;

use serde::Serialize;
use uuid::Uuid;

use crate::db::{Commit, Database, DbError, TmRepository};
use crate::models::{LanguageCode, Project, TmType, TranslationMemory};
use crate::services::{checkpoints, project, project_resources};

#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error(transparent)]
    Database(#[from] DbError),
    #[error("{0}")]
    Project(String),
    #[error("{0}")]
    Link(String),
    #[error(transparent)]
    Checkpoint(#[from] checkpoints::CheckpointError),
    #[error("there is no translation memory {0}")]
    NoMemory(Uuid),
    #[error("memory {0} is not a master memory, so it cannot be the career memory")]
    NotMaster(Uuid),
    #[error("memory {id} is {found}, not {wanted}")]
    WrongLanguages { id: Uuid, found: String, wanted: String },
}

#[derive(Debug, Clone, Serialize)]
pub struct Started {
    pub project: Project,
    pub project_created: bool,
    /// The master memory, linked read-only, when one was named.
    pub master_tm_id: Option<Uuid>,
    pub master_linked: bool,
    /// The project's own memory.
    pub project_tm_id: Option<Uuid>,
    pub project_tm_created: bool,
    /// The first checkpoint.
    pub checkpoint_id: Option<Uuid>,
    pub checkpoint_created: bool,
}

impl Started {
    pub fn changed(&self) -> bool {
        self.project_created || self.master_linked || self.project_tm_created || self.checkpoint_created
    }
}

/// Start a project. With a dry run, only the project step is checked and the
/// rest is described as what would happen.
pub fn start_project(
    db: &Database,
    name: String,
    source: LanguageCode,
    target: LanguageCode,
    path: PathBuf,
    master_tm_id: Option<Uuid>,
    commit: Commit,
) -> Result<Started, StartError> {
    let tms = TmRepository::new(db);
    if let Some(id) = master_tm_id {
        let tm = tms.get_tm(&id)?.ok_or(StartError::NoMemory(id))?;
        if tm.tm_type != TmType::Master {
            return Err(StartError::NotMaster(id));
        }
        if tm.source_lang != source || tm.target_lang != target {
            return Err(StartError::WrongLanguages {
                id,
                found: format!("{} to {}", tm.source_lang, tm.target_lang),
                wanted: format!("{source} to {target}"),
            });
        }
    }
    let outcome = project::create_project_with(db, name.clone(), source.clone(), target.clone(), path, commit)
        .map_err(|error| StartError::Project(error.to_string()))?;
    let mut started = Started {
        project: outcome.project.clone(),
        project_created: outcome.created,
        master_tm_id,
        master_linked: false,
        project_tm_id: None,
        project_tm_created: false,
        checkpoint_id: None,
        checkpoint_created: false,
    };
    if commit.is_preview() {
        started.master_linked = master_tm_id.is_some();
        started.project_tm_created = true;
        started.checkpoint_created = true;
        return Ok(started);
    }
    let project_id = outcome.project.id;
    let links = project_resources::list_tm_links(db, &project_id).map_err(|error| StartError::Link(error.to_string()))?;
    if let Some(master) = master_tm_id {
        if !links.iter().any(|link| link.tm_id == master) {
            project_resources::link_tm(db, &project_id, &master, None, true)
                .map_err(|error| StartError::Link(error.to_string()))?;
            started.master_linked = true;
        }
    }
    // The job's own memory is the writable project memory linked to it, not
    // one found by name.
    let own = links.iter().find(|link| link.tm_type == TmType::Project && !link.read_only).map(|link| link.tm_id);
    started.project_tm_id = match own {
        Some(id) => Some(id),
        None => {
            let mut tm = TranslationMemory::new_master(format!("{name} TM"), source, target);
            tm.tm_type = TmType::Project;
            tms.create_tm(&tm)?;
            project_resources::link_tm(db, &project_id, &tm.id, Some(0), false)
                .map_err(|error| StartError::Link(error.to_string()))?;
            started.project_tm_created = true;
            Some(tm.id)
        }
    };
    let existing = checkpoints::list(db, project_id)?;
    match existing.last() {
        Some(first) => started.checkpoint_id = Some(first.id),
        None => {
            let (checkpoint, created) = checkpoints::create(db, project_id, "Project created", Uuid::new_v4(), false)?;
            started.checkpoint_id = Some(checkpoint.id);
            started.checkpoint_created = created;
        }
    }
    Ok(started)
}
