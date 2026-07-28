//! `housecat-core`: tauri-free core library for HouseCat.
//!
//! Everything the desktop shell and the headless binary share: data models,
//! the SQLite database layer, business logic (TM engine, fuzzy matching, QA),
//! file-format parsers, git integration, machine-translation providers,
//! encryption, character cards, and project context.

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

// File-based character cards
pub mod character;

// Project context (metadata, guidelines)
pub mod project_context;

// Shared application state
pub mod state;

// Database initialization
pub mod init;

// Runtime events core emits for a shell to forward to its UI
pub mod events;

// OS credential store access
pub mod secrets;

// Filesystem and git watching
pub mod watcher;

// Orchestration shared by the desktop shell and the headless binary
pub mod services;

// Re-export commonly used types
pub use db::Database;
pub use state::AppState;
