use clap::{Args, Subcommand};
use uuid::Uuid;
use housecat_core::db::ProjectRepository;
use housecat_core::models::{LanguageCode, Project};

use std::path::Path;

use serde_json::json;
use housecat_core::db::archive_store::AssetStore;
use housecat_core::services::archive::{backup_project_v3, is_successor_archive, restore_project_v3};
use housecat_core::services::workspace_snapshot::{restore_workspace_snapshot, snapshot_workspace};

use super::Runtime;

#[derive(Args)]
pub struct ProjectArgs {
    #[command(subcommand)]
    cmd: ProjectCommand,
}

#[derive(Subcommand)]
enum ProjectCommand {
    /// List all projects
    List,
    /// Get a project by ID
    Get { id: String },
    /// Create a new project
    Create {
        name: String,
        /// Source language code (e.g. en-US, ja-JP)
        source_lang: String,
        /// Target language code
        target_lang: String,
        /// Path for the project directory
        path: String,
    },
    /// Delete a project
    Delete { id: String },
    /// Show project statistics
    Stats { id: String },
    /// List files in a project
    Files { id: String },
    /// Write a complete-history project archive (format 3)
    Backup { id: String, destination: String },
    /// Restore a project archive, dispatching on the archive's own format
    Restore { archive: String },
    /// Capture the whole workspace: every table, asset and journal, activating
    /// none of it
    SnapshotWorkspace { destination: String },
    /// Restore a workspace snapshot into a fresh directory. Nothing is
    /// activated, no provider is enabled and no operation is replayed.
    RestoreWorkspace { archive: String, workspace_dir: String },
}

impl ProjectArgs {
    pub async fn run(&self, rt: &Runtime) -> anyhow::Result<()> {
        let repo = ProjectRepository::new(&rt.db);
        match &self.cmd {
            ProjectCommand::List => {
                let projects = repo.list_projects().map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&projects)?);
            }
            ProjectCommand::Get { id } => {
                let uuid = Uuid::parse_str(id)?;
                let project = repo
                    .get_project_with_live_stats(&uuid)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&project)?);
            }
            ProjectCommand::Create { name, source_lang, target_lang, path } => {
                let source = LanguageCode::new(source_lang)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                let target = LanguageCode::new(target_lang)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                let project_path = std::path::PathBuf::from(path);
                if !project_path.exists() {
                    std::fs::create_dir_all(&project_path)?;
                }
                // Initialize git repo
                if !housecat_core::git::GitRepo::is_repo(&project_path) {
                    housecat_core::git::GitRepo::init(&project_path)
                        .map_err(|e| anyhow::anyhow!("Git init failed: {}", e))?;
                }
                let project = Project::new(name.clone(), source, target, project_path);
                repo.create_project(&project).map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&project)?);
            }
            ProjectCommand::Delete { id } => {
                let uuid = Uuid::parse_str(id)?;
                repo.delete_project(&uuid).map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::json!({ "deleted": id }));
            }
            ProjectCommand::Stats { id } => {
                let uuid = Uuid::parse_str(id)?;
                let project = repo.get_project_with_live_stats(&uuid)
                    .map_err(|e| anyhow::anyhow!("{}", e))?
                    .ok_or_else(|| anyhow::anyhow!("Project not found"))?;
                println!("{}", serde_json::to_string_pretty(&project.stats)?);
            }
            ProjectCommand::Files { id } => {
                let uuid = Uuid::parse_str(id)?;
                let files = repo.list_files(&uuid).map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&files)?);
            }
            ProjectCommand::Backup { id, destination } => {
                let uuid = Uuid::parse_str(id)?;
                let store = AssetStore::for_database(&rt.db);
                let receipt = backup_project_v3(&rt.db, &store, uuid, Path::new(destination))
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&json!({
                    "project_id": uuid.to_string(),
                    "destination": destination,
                    "snapshot_id": receipt.snapshot_id.to_string(),
                    "members": receipt.members.len(),
                }))?);
            }
            ProjectCommand::Restore { archive } => {
                let path = Path::new(archive);
                let store = AssetStore::for_database(&rt.db);
                // The archive's own manifest decides the reader, never the caller.
                let project_id = if is_successor_archive(path).map_err(|e| anyhow::anyhow!("{}", e))? {
                    let root = rt.db.path().parent().map(Path::to_path_buf)
                        .unwrap_or_else(|| std::path::PathBuf::from("."));
                    restore_project_v3(&rt.db, &store, path, &root)
                        .map_err(|e| anyhow::anyhow!("{}", e))?
                        .project_id
                } else {
                    housecat_core::db::restore_project(&rt.db, path)
                        .map_err(|e| anyhow::anyhow!("{}", e))?
                };
                println!("{}", serde_json::to_string_pretty(&json!({
                    "project_id": project_id.to_string(),
                    "archive": archive,
                }))?);
            }
            ProjectCommand::SnapshotWorkspace { destination } => {
                let store = AssetStore::for_database(&rt.db);
                snapshot_workspace(&rt.db, &store, Path::new(destination))
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&json!({
                    "destination": destination,
                }))?);
            }
            ProjectCommand::RestoreWorkspace { archive, workspace_dir } => {
                restore_workspace_snapshot(Path::new(archive), Path::new(workspace_dir))
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&json!({
                    "archive": archive,
                    "workspace_dir": workspace_dir,
                    "activated": false,
                }))?);
            }
        }
        Ok(())
    }
}
