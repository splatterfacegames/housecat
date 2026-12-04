//! Core business logic for HouseCat

pub mod context;
pub mod diff;
pub mod fuzzy;
pub mod icu;
pub mod qa_engine;
pub mod segmentation;
pub mod terminology;
#[cfg(test)]
mod terminology_tests;
pub mod text_analysis;
pub mod tm_engine;

pub use context::*;
pub use diff::*;
pub use fuzzy::*;
pub use qa_engine::*;
pub use segmentation::*;
pub use tm_engine::*;
