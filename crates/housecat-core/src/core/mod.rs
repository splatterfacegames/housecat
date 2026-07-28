//! Core business logic for HouseCat

pub mod tm_engine;
pub mod fuzzy;
pub mod context;
pub mod segmentation;
pub mod qa_engine;
pub mod diff;
pub mod text_analysis;

pub use tm_engine::*;
pub use fuzzy::*;
pub use context::*;
pub use segmentation::*;
pub use qa_engine::*;
pub use diff::*;
pub use text_analysis::*;
