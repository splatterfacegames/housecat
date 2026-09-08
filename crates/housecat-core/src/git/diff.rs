//! Diff operations for comparing versions

use git2::Oid;
use serde::{Deserialize, Serialize};

use super::{GitRepo, GitResult};

impl GitRepo {
    /// Compare two commits/refs
    pub fn compare(&self, from_ref: &str, to_ref: &str) -> GitResult<VersionDiff> {
        let from_commit = self.repo.revparse_single(from_ref)?.peel_to_commit()?;
        let to_commit = self.repo.revparse_single(to_ref)?.peel_to_commit()?;

        let from_tree = from_commit.tree()?;
        let to_tree = to_commit.tree()?;

        let diff = self.repo.diff_tree_to_tree(Some(&from_tree), Some(&to_tree), None)?;

        let mut files = Vec::new();

        diff.foreach(
            &mut |delta: git2::DiffDelta, _: f32| {
                let file = FileDiff {
                    path: delta.new_file().path()
                        .or_else(|| delta.old_file().path())
                        .map(|p: &std::path::Path| p.to_string_lossy().to_string())
                        .unwrap_or_default(),
                    status: match delta.status() {
                        git2::Delta::Added => FileStatus::Added,
                        git2::Delta::Deleted => FileStatus::Deleted,
                        git2::Delta::Modified => FileStatus::Modified,
                        git2::Delta::Renamed => FileStatus::Renamed,
                        git2::Delta::Copied => FileStatus::Copied,
                        _ => FileStatus::Unknown,
                    },
                    old_path: delta.old_file().path().map(|p: &std::path::Path| p.to_string_lossy().to_string()),
                    additions: 0,
                    deletions: 0,
                };
                files.push(file);
                true
            },
            None,
            None,
            None,
        )?;

        // Get line statistics
        let stats = diff.stats()?;

        Ok(VersionDiff {
            from_ref: from_ref.to_string(),
            to_ref: to_ref.to_string(),
            files,
            total_additions: stats.insertions(),
            total_deletions: stats.deletions(),
            files_changed: stats.files_changed(),
        })
    }

    /// Get diff between HEAD and working directory
    pub fn get_working_diff(&self) -> GitResult<VersionDiff> {
        let head = self.repo.head()?.peel_to_tree()?;
        let mut options = git2::DiffOptions::new();
        options.include_untracked(true).recurse_untracked_dirs(true);
        let diff = self
            .repo
            .diff_tree_to_workdir_with_index(Some(&head), Some(&mut options))?;

        let mut files = Vec::new();

        diff.foreach(
            &mut |delta: git2::DiffDelta, _: f32| {
                let file = FileDiff {
                    path: delta.new_file().path()
                        .or_else(|| delta.old_file().path())
                        .map(|p: &std::path::Path| p.to_string_lossy().to_string())
                        .unwrap_or_default(),
                    status: match delta.status() {
                        git2::Delta::Added => FileStatus::Added,
                        git2::Delta::Deleted => FileStatus::Deleted,
                        git2::Delta::Modified => FileStatus::Modified,
                        git2::Delta::Renamed => FileStatus::Renamed,
                        git2::Delta::Copied => FileStatus::Copied,
                        git2::Delta::Untracked => FileStatus::Added,
                        _ => FileStatus::Unknown,
                    },
                    old_path: None,
                    additions: 0,
                    deletions: 0,
                };
                files.push(file);
                true
            },
            None,
            None,
            None,
        )?;

        let stats = diff.stats()?;

        Ok(VersionDiff {
            from_ref: "HEAD".to_string(),
            to_ref: "Working Directory".to_string(),
            files,
            total_additions: stats.insertions(),
            total_deletions: stats.deletions(),
            files_changed: stats.files_changed(),
        })
    }

    /// Get file content as of HEAD, or `None` when HEAD has no such blob.
    ///
    /// A repository with no commits yet also yields `None`: nothing is tracked,
    /// so every file reads as new rather than as an error.
    pub fn get_file_at_head(&self, file_path: &str) -> GitResult<Option<String>> {
        let Ok(head) = self.repo.head() else {
            return Ok(None);
        };
        let commit = head.peel_to_commit()?;
        let tree = commit.tree()?;

        let entry = match tree.get_path(std::path::Path::new(file_path)) {
            Ok(e) => e,
            Err(_) => return Ok(None),
        };

        let blob = self.repo.find_blob(entry.id())?;
        Ok(Some(String::from_utf8_lossy(blob.content()).to_string()))
    }

    /// Get file content at a specific commit
    pub fn get_file_at_commit(&self, commit_id: &str, file_path: &str) -> GitResult<Option<String>> {
        let oid = Oid::from_str(commit_id)?;
        let commit = self.repo.find_commit(oid)?;
        let tree = commit.tree()?;

        let entry: git2::TreeEntry = match tree.get_path(std::path::Path::new(file_path)) {
            Ok(e) => e,
            Err(_) => return Ok(None),
        };

        let blob = self.repo.find_blob(entry.id())?;
        let content = String::from_utf8_lossy(blob.content()).to_string();

        Ok(Some(content))
    }

    /// Generate patch between two commits
    pub fn generate_patch(&self, from_ref: &str, to_ref: &str) -> GitResult<String> {
        let from_commit = self.repo.revparse_single(from_ref)?.peel_to_commit()?;
        let to_commit = self.repo.revparse_single(to_ref)?.peel_to_commit()?;

        let from_tree = from_commit.tree()?;
        let to_tree = to_commit.tree()?;

        let diff = self.repo.diff_tree_to_tree(Some(&from_tree), Some(&to_tree), None)?;

        let mut patch = String::new();
        
        diff.print(git2::DiffFormat::Patch, |_delta: git2::DiffDelta, _hunk: Option<git2::DiffHunk>, line: git2::DiffLine| {
            let origin = line.origin();
            if origin == '+' || origin == '-' || origin == ' ' {
                patch.push(origin);
            }
            patch.push_str(std::str::from_utf8(line.content()).unwrap_or(""));
            true
        })?;

        Ok(patch)
    }
}

/// Diff between two versions
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionDiff {
    pub from_ref: String,
    pub to_ref: String,
    pub files: Vec<FileDiff>,
    pub total_additions: usize,
    pub total_deletions: usize,
    pub files_changed: usize,
}

/// Single file diff
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileDiff {
    pub path: String,
    pub status: FileStatus,
    pub old_path: Option<String>,
    pub additions: usize,
    pub deletions: usize,
}

/// File status in diff
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileStatus {
    Added,
    Deleted,
    Modified,
    Renamed,
    Copied,
    Unknown,
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    use std::fs;

    #[test]
    fn test_compare_commits() {
        let dir = tempdir().unwrap();
        let repo = GitRepo::init(dir.path()).unwrap();
        
        // First commit
        fs::write(dir.path().join("file1.txt"), "Hello").unwrap();
        let commit1 = repo.create_checkpoint("First").unwrap();
        
        // Second commit
        fs::write(dir.path().join("file2.txt"), "World").unwrap();
        let commit2 = repo.create_checkpoint("Second").unwrap();
        
        let diff = repo.compare(&commit1, &commit2).unwrap();
        assert!(diff.files_changed > 0);
    }

    #[test]
    fn test_working_diff() {
        let dir = tempdir().unwrap();
        let repo = GitRepo::init(dir.path()).unwrap();
        
        // Create uncommitted change
        fs::write(dir.path().join("new_file.txt"), "Content").unwrap();
        
        let diff = repo.get_working_diff().unwrap();
        assert!(diff.files.iter().any(|f| f.path == "new_file.txt"));
    }
}
