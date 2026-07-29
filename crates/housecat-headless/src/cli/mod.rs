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
pub mod voice;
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
        // `None` here is load-bearing: it makes core resolve the same
        // platform data directory the desktop app uses, so headless and the
        // GUI operate on one database. Building the path here instead would
        // silently open a different (empty) file.
        let db_path = database_override.map(PathBuf::from);
        let db = housecat_core::init::initialize_database(db_path)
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
