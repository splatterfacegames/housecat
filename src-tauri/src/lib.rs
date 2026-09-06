//! HouseCat - Computer-Assisted Translation Tool
//!
//! A free, open-source CAT tool built with translator sovereignty in mind.
//! Protects translators' translation memories from extraction while enabling
//! direct client relationships.
//!
//! This crate is the Tauri desktop shell; all tauri-free logic lives in
//! `housecat-core`.

// File system watcher
pub mod watcher;

// Tauri IPC commands
pub mod commands;

// Re-export commonly used types
pub use housecat_core::db::Database;
pub use housecat_core::state::AppState;
pub mod startup;
