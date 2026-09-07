//! `housecat-core`: tauri-free core library for HouseCat.
//!
//! Everything a front end shares: data models, the SQLite database layer,
//! business logic (TM engine, fuzzy matching, QA), file-format parsers, git
//! integration and machine-translation providers. Nothing here may depend on
//! tauri, and nothing here may `println!` — the headless binary's stdout is a
//! protocol, so diagnostics go to stderr.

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

// Retry and failure-handling helpers
pub mod resilience;

// File-based character cards, and the one-shot ingest that moves them into
// the database. Referenced by services::character, which is otherwise the
// voice character CRUD both front ends use.
pub mod character;

// Project context (metadata, guidelines)
pub mod project_context;

// Runtime events core emits for a shell to forward to its UI
pub mod events;

// Shared application state
pub mod state;

// Database initialization
pub mod init;

// OS credential store access
pub mod secrets;

// Orchestration shared by the desktop shell and the headless binary
pub mod services;

// Re-export commonly used types
pub use db::Database;
pub use state::AppState;
