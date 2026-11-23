//! Tauri IPC Commands
//!
//! These commands are exposed to the frontend via Tauri's invoke API.

pub mod secrets;
pub mod project;
pub mod segment;
pub mod tm;
pub mod glossary;
pub mod git;
pub mod file;
pub mod mt;
pub mod qa;
pub mod settings;
pub mod watcher;
pub mod character;
pub mod edit;
pub mod batch_edit;
pub mod segmentation;

pub use secrets::*;
pub use project::*;
pub use segment::*;
pub use tm::*;
pub use glossary::*;
pub use git::*;
pub use file::*;
pub use mt::*;
pub use qa::*;
pub use settings::*;
pub use watcher::*;
pub use character::*;
pub use edit::*;
pub use batch_edit::*;
pub use segmentation::*;

pub mod variant;
pub mod voice;
pub use variant::*;
pub use voice::*;
