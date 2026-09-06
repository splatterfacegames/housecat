//! Tauri IPC Commands
//!
//! These commands are exposed to the frontend via Tauri's invoke API.

pub mod project;
pub mod segment;
pub mod edit;
pub mod tm;
pub mod glossary;
pub mod git;
pub mod file;
pub mod mt;
pub mod qa;
pub mod settings;
pub mod watcher;
pub mod character_card;
pub mod character;
pub mod voice;
pub mod analysis;
pub mod prompt;
pub mod revision;
pub mod project_context;
pub mod secrets;

pub use project::*;
pub use segment::*;
pub use edit::*;
pub use tm::*;
pub use glossary::*;
pub use git::*;
pub use file::*;
pub use mt::*;
pub use qa::*;
pub use settings::*;
pub use watcher::*;
pub use character_card::*;
pub use character::*;
pub use voice::*;
pub use analysis::*;
pub use prompt::*;
pub use revision::*;
pub use project_context::*;
pub use secrets::*;
