//! CLI subcommand modules.

pub mod project;
pub mod file;
pub mod segment;
pub mod tm;
pub mod glossary;
pub mod pretranslate;
pub mod mt;
pub mod qa;
pub mod git;
pub mod character;
pub mod context;
pub mod prompt;
pub mod db;

use std::path::PathBuf;
use std::sync::Arc;
use housecat_core::Database;
use housecat_core::state::AppState;

/// Shared runtime context for all CLI commands.
#[derive(Clone)]
pub struct Runtime {
    pub db: Arc<Database>,
    state: AppState,
}

impl Runtime {
    pub fn new(database_override: Option<String>) -> anyhow::Result<Self> {
        let db_path = match database_override {
            Some(p) => PathBuf::from(p),
            None => {
                let base_dirs = directories::BaseDirs::new().ok_or_else(|| {
                    anyhow::anyhow!("Could not determine data directory")
                })?;
                let data_dir = base_dirs.data_dir().to_path_buf();
                data_dir.join("housecat").join("housecat.db")
            }
        };
        let db = housecat_core::init::initialize_database(Some(db_path))
            .map_err(|e| anyhow::anyhow!("{}", e))?;
        let db = Arc::new(db);
        Ok(Self {
            state: AppState { db: Arc::clone(&db) },
            db,
        })
    }

    pub fn state(&self) -> &AppState {
        &self.state
    }
}
