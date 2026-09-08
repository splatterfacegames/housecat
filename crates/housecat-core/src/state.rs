//! Shared application state.

use std::sync::Arc;

use crate::db::Database;

/// Application state
#[derive(Clone)]
pub struct AppState {
    pub db: Arc<Database>,
}
