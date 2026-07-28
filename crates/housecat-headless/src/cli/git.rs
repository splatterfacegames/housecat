use clap::{Args, Subcommand};
use std::path::PathBuf;
use uuid::Uuid;
use housecat_core::db::{ProjectRepository, SegmentRepository};
use housecat_core::git::GitRepo;
use housecat_core::parser::{BilingualParser, detect_format, ParsedSegment};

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
                println!(r#"{{"commit": "{}"}}"#, commit_id);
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
                println!(r#"{{"branch": "{}"}}"#, name);
            }
            GitCommand::Switch { path, name } => {
                let repo = GitRepo::open(&PathBuf::from(path))
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                repo.switch_branch(name)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!(r#"{{"switched": "{}"}}"#, name);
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
                let repo_path = PathBuf::from(repo_path);
                let full_path = repo_path.join(file_path);
                let format = housecat_core::models::FileFormat::from_path(&full_path);
                let repo = GitRepo::open(&repo_path)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                let head_content = repo.get_file_at_head(file_path)
                    .unwrap_or_default();

                let current = std::fs::read_to_string(&full_path)?;

                // Parse both versions and diff
                let head_segments = if let Some(ref head) = head_content {
                    parse_for_diff(&full_path, format, head).unwrap_or_default()
                } else {
                    Vec::new()
                };
                let current_segments = parse_for_diff(&full_path, format, &current).unwrap_or_default();

                let mut changes = Vec::new();
                let max_len = head_segments.len().max(current_segments.len());
                for i in 0..max_len {
                    let old = head_segments.get(i);
                    let new = current_segments.get(i);
                    if old.map(|o| &o.target) != new.map(|n| &n.target) {
                        changes.push(serde_json::json!({
                            "index": i,
                            "source": new.map(|s| &s.source).or_else(|| old.map(|s| &s.source)),
                            "old_target": old.map(|s| &s.target),
                            "new_target": new.map(|s| &s.target),
                        }));
                    }
                }
                println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                    "path": file_path,
                    "changes": changes,
                }))?);
            }
        }
        Ok(())
    }
}

struct SegWithTarget {
    source: String,
    target: String,
}

fn parse_for_diff(_path: &PathBuf, format: housecat_core::models::FileFormat, content: &str) -> Result<Vec<SegWithTarget>, String> {
    let temp = std::env::temp_dir().join("housecat_diff_tmp");
    std::fs::write(&temp, content).map_err(|e| e.to_string())?;
    let result = match format {
        housecat_core::models::FileFormat::Xliff | housecat_core::models::FileFormat::Xliff2 => {
            housecat_core::parser::XliffParser::new().parse_file(&temp)
        }
        housecat_core::models::FileFormat::SdlXliff => {
            housecat_core::parser::SdlXliffParser::new().parse_file(&temp)
        }
        housecat_core::models::FileFormat::Json => {
            housecat_core::parser::JsonI18nParser::new().parse_file(&temp)
        }
        housecat_core::models::FileFormat::Srt => {
            housecat_core::parser::SrtParser::new().parse_file(&temp)
        }
        housecat_core::models::FileFormat::Po => {
            housecat_core::parser::PoParser::new().parse_file(&temp)
        }
        _ => return Ok(Vec::new()),
    }.map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&temp);
    Ok(result.segments.into_iter().map(|s| SegWithTarget {
        source: s.source,
        target: s.target,
    }).collect())
}
