//! Git integration using libgit2 (git2-rs)
//!
//! Provides version control for translation projects without requiring
//! system Git installation.

pub mod repo;
pub mod branch;
pub mod commit;
pub mod diff;

pub use repo::{GitRepo, GitError, GitResult, BranchInfo, ExtensionAnalysis, UntrackedFile, GitFileChange};
pub use branch::MergeResult;
pub use commit::{CommitInfo, CommitGraph, VisualGraphNode, VisualBranchInfo, Connection};
pub use diff::VersionDiff;
