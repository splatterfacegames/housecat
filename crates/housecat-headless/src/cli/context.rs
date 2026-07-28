use clap::{Args, Subcommand};
use std::path::PathBuf;
use housecat_core::project_context::ProjectContextManager;

use super::Runtime;

#[derive(Args)]
pub struct ContextArgs {
    #[command(subcommand)]
    cmd: ContextCommand,
}

#[derive(Subcommand)]
enum ContextCommand {
    /// Get project context
    Get {
        project_path: String,
    },
    /// Get project context formatted for prompt injection
    Prompt {
        project_path: String,
    },
    /// Save project context (reads JSON from stdin)
    Save {
        project_path: String,
    },
}

impl ContextArgs {
    pub async fn run(&self, _rt: &Runtime) -> anyhow::Result<()> {
        match &self.cmd {
            ContextCommand::Get { project_path } => {
                let manager = ProjectContextManager::new(&PathBuf::from(project_path));
                let context = manager.get_context()
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&context)?);
            }
            ContextCommand::Prompt { project_path } => {
                let manager = ProjectContextManager::new(&PathBuf::from(project_path));
                let context = manager.get_context()
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                // The prompt block is the result, but stdout is JSON, so it is
                // emitted as a JSON string rather than raw text.
                println!("{}", serde_json::json!(context.to_prompt_context()));
            }
            ContextCommand::Save { project_path } => {
                let manager = ProjectContextManager::new(&PathBuf::from(project_path));
                // Read JSON from stdin
                let mut input = String::new();
                std::io::Read::read_to_string(&mut std::io::stdin(), &mut input)?;
                let context: housecat_core::project_context::ProjectContext =
                    serde_json::from_str(&input)?;
                manager.save_context(&context)
                    .map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::json!({ "saved": true }));
            }
        }
        Ok(())
    }
}
