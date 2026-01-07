//! Git integration using libgit2 (git2-rs)
//!
//! Provides version control for translation projects without requiring
//! system Git installation.

pub mod repo;
pub mod branch;
pub mod commit;
pub mod diff;

pub use repo::*;
pub use branch::*;
pub use commit::*;
pub use diff::*;
