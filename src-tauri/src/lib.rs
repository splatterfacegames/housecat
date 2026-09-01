//! HouseCat - Computer-Assisted Translation Tool
//!
//! A free, open-source CAT tool built with translator sovereignty in mind.
//! Protects translators' translation memories from extraction while enabling
//! direct client relationships.
#![allow(clippy::type_complexity, clippy::too_many_arguments, clippy::ptr_arg)]

// Data models
pub mod models;

// Database layer (SQLite with FTS5)
pub mod db;

// Core business logic (TM engine, fuzzy matching, QA)
pub mod core;

// File format parsers (XLIFF, TMX, DOCX, etc.)
pub mod parser;

// Git integration for version control
pub mod git;

// Machine Translation providers
pub mod mt;

// Encryption for secure sync
pub mod crypto;

// File system watcher
pub mod watcher;

// Tauri IPC commands
pub mod commands;

// Re-export commonly used types
pub use commands::project::AppState;
pub use db::Database;
