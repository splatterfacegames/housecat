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

        let refname = format!("refs/heads/{}", name);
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
        
        let message = format!("Merge branch '{}'", branch_name);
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
}
