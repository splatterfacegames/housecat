use clap::{Args, Subcommand};
use std::path::PathBuf;
use housecat_core::git::GitRepo;
use housecat_core::services::git_diff::{self, FileDiffRequest, SegmentFormats};

use super::Runtime;

#[derive(Args)]
pub struct GitArgs {
    #[command(subcommand)]
    cmd: GitCommand,
}

#[derive(Subcommand)]
enum GitCommand {
    /// Create a checkpoint (commit all changes)
    Checkpoint {
        /// Path to project directory
        path: String,
        /// Commit message
        message: String,
    },
    /// Show commit history
    History {
        path: String,
        #[arg(long, default_value = "20")]
        max: usize,
    },
    /// Show working tree diff
    Diff {
        path: String,
    },
    /// List branches
    Branches {
        path: String,
    },
    /// Create a branch
    CreateBranch {
        path: String,
        name: String,
        #[arg(long)]
        message: Option<String>,
    },
    /// Switch to a branch
    Switch {
        path: String,
        name: String,
    },
    /// Show changed files
    Status {
        path: String,
    },
    /// List untracked files
    Untracked {
        path: String,
    },
    /// Show segment-level diff for a file
    SegmentDiff {
        repo_path: String,
        file_path: String,
    },
}

impl GitArgs {
    pub async fn run(&self, _rt: &Runtime) -> anyhow::Result<()> {
        match &self.cmd {
            GitCommand::Checkpoint { path, message } => {
                let repo = GitRepo::open(&PathBuf::from(path))
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                let commit_id = repo.create_checkpoint(message)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::json!({ "commit": commit_id.to_string() }));
            }
            GitCommand::History { path, max } => {
                let repo = GitRepo::open(&PathBuf::from(path))
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                let history = repo.get_history(Some(*max))
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&history)?);
            }
            GitCommand::Diff { path } => {
                let repo = GitRepo::open(&PathBuf::from(path))
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                let diff = repo.get_working_diff()
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&diff)?);
            }
            GitCommand::Branches { path } => {
                let repo = GitRepo::open(&PathBuf::from(path))
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                let branches = repo.list_branches()
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&branches)?);
            }
            GitCommand::CreateBranch { path, name, message } => {
                let repo = GitRepo::open(&PathBuf::from(path))
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                repo.create_branch(name, message.as_deref().unwrap_or("Create branch"))
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::json!({ "branch": name }));
            }
            GitCommand::Switch { path, name } => {
                let repo = GitRepo::open(&PathBuf::from(path))
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                repo.switch_branch(name)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::json!({ "switched": name }));
            }
            GitCommand::Status { path } => {
                let repo = GitRepo::open(&PathBuf::from(path))
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                let status = repo.get_changed_files()
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&status)?);
            }
            GitCommand::Untracked { path } => {
                let repo = GitRepo::open(&PathBuf::from(path))
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                let untracked = repo.get_untracked_files()
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&untracked)?);
            }
            GitCommand::SegmentDiff { repo_path, file_path } => {
                // Same orchestration the desktop shell runs; the CLI keeps its
                // own flatter JSON shape, with absent sides reported as null.
                let request = FileDiffRequest::new(PathBuf::from(repo_path), file_path.as_str())
                    .with_segment_formats(SegmentFormats::AllParsable);
                let diff = git_diff::file_diff(&request)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;

                let changes: Vec<_> = diff.segments.iter().map(|seg| serde_json::json!({
                    "index": seg.index,
                    "source": seg.source,
                    "old_target": (seg.change_type != "added").then(|| &seg.old_target),
                    "new_target": (seg.change_type != "deleted").then(|| &seg.new_target),
                })).collect();

                println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                    "path": diff.path,
                    "changes": changes,
                }))?);
            }
        }
        Ok(())
    }
}
