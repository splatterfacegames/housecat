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

        let diff = self
            .repo
            .diff_tree_to_tree(Some(&from_tree), Some(&to_tree), None)?;

        let files = collect_file_diffs(&diff)?;
        let stats = diff.stats()?;

        Ok(VersionDiff {
            from_ref: from_ref.to_string(),
            to_ref: to_ref.to_string(),
            files,
            stats: DiffStats {
                files_changed: stats.files_changed(),
                insertions: stats.insertions(),
                deletions: stats.deletions(),
            },
        })
    }

    /// Get diff between HEAD and working directory
    pub fn get_working_diff(&self) -> GitResult<VersionDiff> {
        let head = self.repo.head()?.peel_to_tree()?;
        let mut options = git2::DiffOptions::new();
        options
            .include_untracked(true)
            .recurse_untracked_dirs(true)
            .show_untracked_content(true);
        let diff = self
            .repo
            .diff_tree_to_workdir_with_index(Some(&head), Some(&mut options))?;

        let files = collect_file_diffs(&diff)?;
        let stats = diff.stats()?;

        Ok(VersionDiff {
            from_ref: "HEAD".to_string(),
            to_ref: "Working Directory".to_string(),
            files,
            stats: DiffStats {
                files_changed: stats.files_changed(),
                insertions: stats.insertions(),
                deletions: stats.deletions(),
            },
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
    pub fn get_file_at_commit(
        &self,
        commit_id: &str,
        file_path: &str,
    ) -> GitResult<Option<String>> {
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

    /// Get file content at an arbitrary revision — branch name, tag, commit
    /// id, or `HEAD` (unborn-safe). Returns `None` when the file is absent at
    /// that revision.
    pub fn get_file_at_ref(&self, reference: &str, file_path: &str) -> GitResult<Option<String>> {
        if reference == "HEAD" {
            return self.get_file_at_head(file_path);
        }
        let commit = self.repo.revparse_single(reference)?.peel_to_commit()?;
        let tree = commit.tree()?;
        match tree.get_path(std::path::Path::new(file_path)) {
            Ok(entry) => {
                let blob = self.repo.find_blob(entry.id())?;
                Ok(Some(String::from_utf8_lossy(blob.content()).to_string()))
            }
            Err(_) => Ok(None),
        }
    }

    /// Generate patch between two commits
    pub fn generate_patch(&self, from_ref: &str, to_ref: &str) -> GitResult<String> {
        let from_commit = self.repo.revparse_single(from_ref)?.peel_to_commit()?;
        let to_commit = self.repo.revparse_single(to_ref)?.peel_to_commit()?;

        let from_tree = from_commit.tree()?;
        let to_tree = to_commit.tree()?;

        let diff = self
            .repo
            .diff_tree_to_tree(Some(&from_tree), Some(&to_tree), None)?;

        let mut patch = String::new();

        diff.print(
            git2::DiffFormat::Patch,
            |_delta: git2::DiffDelta, _hunk: Option<git2::DiffHunk>, line: git2::DiffLine| {
                let origin = line.origin();
                if origin == '+' || origin == '-' || origin == ' ' {
                    patch.push(origin);
                }
                patch.push_str(std::str::from_utf8(line.content()).unwrap_or(""));
                true
            },
        )?;

        Ok(patch)
    }
}

/// Walk a `git2::Diff` and collect per-file diffs with hunks and line-level
/// detail, in the shape the desktop's declared `VersionDiff` contract expects.
fn collect_file_diffs(diff: &git2::Diff) -> GitResult<Vec<FileDiff>> {
    use std::cell::RefCell;

    let files = RefCell::new(Vec::new());

    diff.foreach(
        &mut |delta: git2::DiffDelta, _: f32| {
            let path = delta
                .new_file()
                .path()
                .or_else(|| delta.old_file().path())
                .map(|p: &std::path::Path| p.to_string_lossy().to_string())
                .unwrap_or_default();
            let status = match delta.status() {
                git2::Delta::Added | git2::Delta::Untracked | git2::Delta::Copied => {
                    FileStatus::Added
                }
                git2::Delta::Deleted => FileStatus::Deleted,
                git2::Delta::Renamed => FileStatus::Renamed,
                _ => FileStatus::Modified,
            };
            files.borrow_mut().push(FileDiff {
                filename: path,
                status,
                old_path: delta
                    .old_file()
                    .path()
                    .map(|p: &std::path::Path| p.to_string_lossy().to_string()),
                additions: 0,
                deletions: 0,
                hunks: Vec::new(),
            });
            true
        },
        None,
        Some(&mut |_delta: git2::DiffDelta, hunk: git2::DiffHunk| {
            if let Some(file) = files.borrow_mut().last_mut() {
                file.hunks.push(DiffHunk {
                    old_start: hunk.old_start(),
                    old_lines: hunk.old_lines() as usize,
                    new_start: hunk.new_start(),
                    new_lines: hunk.new_lines() as usize,
                    lines: Vec::new(),
                });
            }
            true
        }),
        Some(&mut |_delta: git2::DiffDelta,
                   _hunk: Option<git2::DiffHunk>,
                   line: git2::DiffLine| {
            let line_type = match line.origin() {
                '+' => DiffLineType::Addition,
                '-' => DiffLineType::Deletion,
                ' ' => DiffLineType::Context,
                // File/hunk headers, binary markers, "\ No newline" notes, etc.
                _ => return true,
            };
            let mut borrowed = files.borrow_mut();
            if let Some(file) = borrowed.last_mut() {
                if line_type == DiffLineType::Addition {
                    file.additions += 1;
                } else if line_type == DiffLineType::Deletion {
                    file.deletions += 1;
                }
                if let Some(hunk) = file.hunks.last_mut() {
                    hunk.lines.push(DiffLine {
                        line_type,
                        content: String::from_utf8_lossy(line.content()).into_owned(),
                        old_line_number: line.old_lineno(),
                        new_line_number: line.new_lineno(),
                    });
                }
            }
            true
        }),
    )?;

    Ok(files.into_inner())
}

/// Diff between two versions
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionDiff {
    pub from_ref: String,
    pub to_ref: String,
    pub files: Vec<FileDiff>,
    pub stats: DiffStats,
}

/// Aggregate line statistics for a diff
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct DiffStats {
    pub files_changed: usize,
    pub insertions: usize,
    pub deletions: usize,
}

/// Single file diff
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileDiff {
    /// Repository-relative path (new path for renames)
    pub filename: String,
    pub status: FileStatus,
    /// Previous path for renamed files
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_path: Option<String>,
    pub additions: usize,
    pub deletions: usize,
    pub hunks: Vec<DiffHunk>,
}

/// A hunk of changed lines within a file diff
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffHunk {
    pub old_start: u32,
    pub old_lines: usize,
    pub new_start: u32,
    pub new_lines: usize,
    pub lines: Vec<DiffLine>,
}

/// A single line inside a diff hunk
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffLine {
    pub line_type: DiffLineType,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_line_number: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_line_number: Option<u32>,
}

/// Diff line classification
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffLineType {
    Context,
    Addition,
    Deletion,
}

/// File status in diff
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileStatus {
    Added,
    Deleted,
    Modified,
    Renamed,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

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
        assert!(diff.stats.files_changed > 0);
    }

    #[test]
    fn test_compare_produces_hunks_and_line_stats() {
        let dir = tempdir().unwrap();
        let repo = GitRepo::init(dir.path()).unwrap();

        fs::write(dir.path().join("f.txt"), "one\ntwo\nthree\n").unwrap();
        let c1 = repo.create_checkpoint("c1").unwrap();
        fs::write(dir.path().join("f.txt"), "one\nTWO\nthree\n").unwrap();
        let c2 = repo.create_checkpoint("c2").unwrap();

        let diff = repo.compare(&c1, &c2).unwrap();
        assert_eq!(diff.stats.files_changed, 1);
        assert_eq!(diff.stats.insertions, 1);
        assert_eq!(diff.stats.deletions, 1);

        let file = &diff.files[0];
        assert_eq!(file.filename, "f.txt");
        assert_eq!(file.status, FileStatus::Modified);
        assert_eq!(file.additions, 1);
        assert_eq!(file.deletions, 1);
        assert_eq!(file.hunks.len(), 1);

        let hunk = &file.hunks[0];
        assert!(hunk
            .lines
            .iter()
            .any(|l| { l.line_type == DiffLineType::Addition && l.content.contains("TWO") }));
        assert!(hunk
            .lines
            .iter()
            .any(|l| { l.line_type == DiffLineType::Deletion && l.content.contains("two") }));
        assert!(hunk
            .lines
            .iter()
            .any(|l| { l.line_type == DiffLineType::Context && l.content.contains("one") }));
    }

    #[test]
    fn test_get_file_at_ref_resolves_branch_names() {
        let dir = tempdir().unwrap();
        let repo = GitRepo::init(dir.path()).unwrap();

        fs::write(dir.path().join("f.txt"), "on master").unwrap();
        repo.create_checkpoint("c1").unwrap();

        repo.create_branch("other", "o").unwrap();
        repo.switch_branch("other").unwrap();
        fs::write(dir.path().join("f.txt"), "on other").unwrap();
        repo.create_checkpoint("c2").unwrap();

        assert_eq!(
            repo.get_file_at_ref("master", "f.txt").unwrap().as_deref(),
            Some("on master")
        );
        assert_eq!(
            repo.get_file_at_ref("other", "f.txt").unwrap().as_deref(),
            Some("on other")
        );
        assert_eq!(repo.get_file_at_ref("other", "missing.txt").unwrap(), None);
        assert!(repo.get_file_at_ref("no-such-ref", "f.txt").is_err());
    }

    #[test]
    fn test_working_diff() {
        let dir = tempdir().unwrap();
        let repo = GitRepo::init(dir.path()).unwrap();

        // Create uncommitted change
        fs::write(dir.path().join("new_file.txt"), "Content").unwrap();

        let diff = repo.get_working_diff().unwrap();
        let file = diff
            .files
            .iter()
            .find(|f| f.filename == "new_file.txt")
            .unwrap();
        assert_eq!(file.status, FileStatus::Added);
        // Untracked content is diffed, so the new file's lines appear as additions
        assert!(file.additions > 0);
    }
}
