use clap::{Args, Subcommand};

use super::Runtime;

#[derive(Args)]
pub struct DbArgs {
    #[command(subcommand)]
    cmd: DbCommand,
}

#[derive(Subcommand)]
enum DbCommand {
    /// Show database statistics
    Stats,
    /// Show database file path
    Path,
    /// Vacuum the database (reclaim space)
    Vacuum,
    /// Backup the database
    Backup {
        /// Destination path for the backup
        dest: String,
    },
}

impl DbArgs {
    pub async fn run(&self, rt: &Runtime) -> anyhow::Result<()> {
        match &self.cmd {
            DbCommand::Stats => {
                let stats = rt.db.stats().map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                    "size_bytes": stats.size_bytes,
                    "size_mb": stats.size_mb(),
                    "page_count": stats.page_count,
                    "freelist_count": stats.freelist_count,
                    "path": rt.db.path().to_string_lossy(),
                }))?);
            }
            DbCommand::Path => {
                // Still just the path, but as a JSON string: stdout is JSON.
                println!("{}", serde_json::json!(rt.db.path().to_string_lossy()));
            }
            DbCommand::Vacuum => {
                rt.db.vacuum().map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::json!({ "vacuumed": true }));
            }
            DbCommand::Backup { dest } => {
                let dest_path = std::path::PathBuf::from(dest);
                rt.db.backup(&dest_path).map_err(|e| anyhow::anyhow!("{}", e))?;
                println!("{}", serde_json::json!({ "backed_up": dest_path.to_string_lossy() }));
            }
        }
        Ok(())
    }
}
