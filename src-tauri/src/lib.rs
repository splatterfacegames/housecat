//! HouseCat - Computer-Assisted Translation Tool
//!
//! A free, open-source CAT tool built with translator sovereignty in mind.
//! Protects translators' translation memories from extraction while enabling
//! direct client relationships.

// The tauri-free core library. Re-exported at the crate root so the existing
// `crate::db::...` paths in commands/ keep resolving: this split is a move, not
// a rewrite of every call site.
pub use housecat_core::{core, db, git, init, models, mt, parser, resilience, services};

// File system watcher (forwards core events to the webview)
pub mod watcher;

// Tauri IPC commands
pub mod commands;

// Re-export commonly used types
pub use commands::project::AppState;
pub use db::Database;
