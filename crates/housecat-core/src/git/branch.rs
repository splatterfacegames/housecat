//! Branch operations

use git2::{BranchType, Signature};
use serde::{Deserialize, Serialize};

use super::{GitError, GitRepo, GitResult};

impl GitRepo {
    /// Create a new branch
    pub fn create_branch(&self, name: &str, message: &str) -> GitResult<()> {
        // First commit any staged changes
        if self.has_changes()? {
            self.create_checkpoint(message)?;
        }

        let head_commit = self.repo.head()?.peel_to_commit()?;
        self.repo.branch(name, &head_commit, false)?;
        
        Ok(())
    }

    /// Switch to a branch
    pub fn switch_branch(&self, name: &str) -> GitResult<()> {
        // Check for uncommitted changes
        if self.has_changes()? {
            return Err(GitError::InvalidOperation(
                "Cannot switch branches with uncommitted changes".to_string()
            ));
        }

        let refname = format!("refs/heads/{name}");
        let obj = self.repo.revparse_single(&refname)?;
        self.repo.checkout_tree(&obj, None)?;
        self.repo.set_head(&refname)?;
        
        Ok(())
    }

    /// Delete a branch
    pub fn delete_branch(&self, name: &str) -> GitResult<()> {
        // Cannot delete current branch
        if self.current_branch()? == name {
            return Err(GitError::InvalidOperation(
                "Cannot delete the current branch".to_string()
            ));
        }

        let mut branch = self.repo.find_branch(name, BranchType::Local)?;
        branch.delete()?;
        
        Ok(())
    }

    /// Rename a branch
    pub fn rename_branch(&self, old_name: &str, new_name: &str) -> GitResult<()> {
        let mut branch = self.repo.find_branch(old_name, BranchType::Local)?;
        branch.rename(new_name, false)?;
        Ok(())
    }

    /// Merge a branch into current
    pub fn merge_branch(&self, branch_name: &str) -> GitResult<MergeResult> {
        // A dirty working tree can be clobbered by the merge checkout; fail
        // before touching anything, same as switch_branch.
        if self.has_changes()? {
            return Err(GitError::InvalidOperation(
                "Cannot merge with uncommitted changes".to_string(),
            ));
        }

        let annotated_commit = self.repo.find_branch(branch_name, BranchType::Local)?
            .get()
            .peel_to_commit()?;
        
        let fetch_commit = self.repo.find_annotated_commit(annotated_commit.id())?;
        
        let (analysis, _) = self.repo.merge_analysis(&[&fetch_commit])?;

        if analysis.is_up_to_date() {
            return Ok(MergeResult::UpToDate);
        }

        if analysis.is_fast_forward() {
            // Fast-forward merge
            let refname = format!("refs/heads/{}", self.current_branch()?);
            let mut reference = self.repo.find_reference(&refname)?;
            reference.set_target(annotated_commit.id(), "Fast-forward merge")?;
            self.repo.set_head(&refname)?;
            self.repo.checkout_head(Some(git2::build::CheckoutBuilder::default().force()))?;
            
            return Ok(MergeResult::FastForward);
        }

        // Normal merge
        self.repo.merge(&[&fetch_commit], None, None)?;
        
        // Check for conflicts
        let mut index = self.repo.index()?;
        if index.has_conflicts() {
            return Ok(MergeResult::Conflict);
        }

        // Create merge commit
        let sig = Signature::now("HouseCat", "housecat@local")?;
        let tree_id = index.write_tree()?;
        let tree = self.repo.find_tree(tree_id)?;
        
        let head = self.repo.head()?.peel_to_commit()?;
        let merge_commit = self.repo.find_commit(annotated_commit.id())?;
        
        let message = format!("Merge branch '{branch_name}'");
        self.repo.commit(
            Some("HEAD"),
            &sig,
            &sig,
            &message,
            &tree,
            &[&head, &merge_commit],
        )?;

        self.repo.cleanup_state()?;
        
        Ok(MergeResult::Merged)
    }

    /// Whether a merge is currently in progress (MERGE_HEAD present).
    pub fn is_merging(&self) -> bool {
        self.repo.state() == git2::RepositoryState::Merge
    }

    /// Repo-relative paths of files with unresolved merge conflicts.
    /// Empty when no merge is in progress or every conflict is resolved.
    pub fn merge_conflicts(&self) -> GitResult<Vec<String>> {
        let index = self.repo.index()?;
        let mut paths = Vec::new();
        for conflict in index.conflicts()? {
            let conflict = conflict?;
            let entry = conflict.our.or(conflict.their).or(conflict.ancestor);
            if let Some(entry) = entry {
                let path = String::from_utf8_lossy(&entry.path).into_owned();
                if !paths.contains(&path) {
                    paths.push(path);
                }
            }
        }
        Ok(paths)
    }

    /// Abort an in-progress merge: hard-reset the working tree to HEAD and
    /// clear merge state. Errors when no merge is in progress.
    pub fn abort_merge(&self) -> GitResult<()> {
        if !self.is_merging() {
            return Err(GitError::InvalidOperation(
                "No merge in progress".to_string(),
            ));
        }
        let head = self.repo.head()?.peel_to_commit()?;
        self.repo
            .reset(head.as_object(), git2::ResetType::Hard, None)?;
        self.repo.cleanup_state()?;
        Ok(())
    }
}

/// Result of a merge operation
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MergeResult {
    /// Already up to date
    UpToDate,
    /// Fast-forward merge completed
    FastForward,
    /// Normal merge completed
    Merged,
    /// Merge has conflicts
    Conflict,
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    use std::fs;

    #[test]
    fn test_create_and_switch_branch() {
        let dir = tempdir().unwrap();
        let repo = GitRepo::init(dir.path()).unwrap();
        
        repo.create_branch("feature", "Create feature branch").unwrap();
        
        let branches = repo.list_branches().unwrap();
        assert!(branches.iter().any(|b| b.name == "feature"));
        
        repo.switch_branch("feature").unwrap();
        assert_eq!(repo.current_branch().unwrap(), "feature");
    }

    #[test]
    fn test_merge_branch() {
        let dir = tempdir().unwrap();
        let repo = GitRepo::init(dir.path()).unwrap();
        
        // Create and switch to feature branch
        repo.create_branch("feature", "Create feature").unwrap();
        repo.switch_branch("feature").unwrap();
        
        // Make a change
        fs::write(dir.path().join("test.txt"), "Hello").unwrap();
        repo.stage_all().unwrap();
        repo.create_checkpoint("Add test file").unwrap();
        
        // Switch back to master and merge
        repo.switch_branch("master").unwrap();
        let result = repo.merge_branch("feature").unwrap();
        
        assert!(matches!(result, MergeResult::FastForward | MergeResult::Merged));
    }

    #[test]
    fn test_merge_conflict_reports_files_and_aborts_cleanly() {
        let dir = tempdir().unwrap();
        let repo = GitRepo::init(dir.path()).unwrap();

        fs::write(dir.path().join("f.txt"), "base\n").unwrap();
        repo.create_checkpoint("base").unwrap();

        repo.create_branch("other", "branch").unwrap();
        repo.switch_branch("other").unwrap();
        fs::write(dir.path().join("f.txt"), "other\n").unwrap();
        repo.create_checkpoint("other edit").unwrap();

        repo.switch_branch("master").unwrap();
        fs::write(dir.path().join("f.txt"), "master\n").unwrap();
        repo.create_checkpoint("master edit").unwrap();

        assert!(!repo.is_merging());
        let result = repo.merge_branch("other").unwrap();
        assert_eq!(result, MergeResult::Conflict);
        assert!(repo.is_merging());
        assert_eq!(repo.merge_conflicts().unwrap(), vec!["f.txt".to_string()]);

        repo.abort_merge().unwrap();
        assert!(!repo.is_merging());
        assert_eq!(repo.merge_conflicts().unwrap(), Vec::<String>::new());
        let restored = fs::read_to_string(dir.path().join("f.txt")).unwrap();
        assert_eq!(restored.trim_end(), "master");
    }

    #[test]
    fn test_merge_refuses_dirty_working_tree() {
        let dir = tempdir().unwrap();
        let repo = GitRepo::init(dir.path()).unwrap();

        fs::write(dir.path().join("f.txt"), "committed\n").unwrap();
        repo.create_checkpoint("base").unwrap();
        repo.create_branch("other", "branch").unwrap();

        // A tracked-file edit is what has_changes reports.
        fs::write(dir.path().join("f.txt"), "uncommitted\n").unwrap();

        let err = repo.merge_branch("other").unwrap_err();
        assert!(err.to_string().contains("uncommitted changes"));
    }

    #[test]
    fn test_abort_merge_requires_merge_in_progress() {
        let dir = tempdir().unwrap();
        let repo = GitRepo::init(dir.path()).unwrap();
        assert!(repo.abort_merge().is_err());
    }
}
