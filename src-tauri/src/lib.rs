//! HouseCat - Computer-Assisted Translation Tool
//!
//! A free, open-source CAT tool built with translator sovereignty in mind.
//! Protects translators' translation memories from extraction while enabling
//! direct client relationships.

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

// File-based character cards
pub mod character;

// Project context (metadata, guidelines)
pub mod project_context;

// Tauri IPC commands
pub mod commands;

// Re-export commonly used types
pub use commands::project::AppState;
pub use db::Database;
