//! Core business logic for HouseCat

pub mod text_analysis;
pub mod tm_engine;
pub mod fuzzy;
pub mod context;
pub mod segmentation;
pub mod terminology;
#[cfg(test)]
mod terminology_tests;
pub mod qa_engine;
pub mod diff;

pub use tm_engine::*;
pub use fuzzy::*;
pub use context::*;
pub use segmentation::*;
pub use qa_engine::*;
pub use diff::*;
