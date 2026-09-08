use clap::{Args, Subcommand};
use uuid::Uuid;
use housecat_core::db::ProjectRepository;
use housecat_core::models::{LanguageCode, Project};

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
        }
        Ok(())
    }
}
