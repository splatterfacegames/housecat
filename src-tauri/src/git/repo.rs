//! Repository management

use std::path::{Path, PathBuf};
use git2::{Repository, Signature, IndexAddOption};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Error, Debug)]
pub enum GitError {
    #[error("Git error: {0}")]
    Git(#[from] git2::Error),
    
    #[error("Repository not found at {0}")]
    NotFound(PathBuf),
    
    #[error("Repository already exists at {0}")]
    AlreadyExists(PathBuf),
    
    #[error("Invalid operation: {0}")]
    InvalidOperation(String),
}

pub type GitResult<T> = Result<T, GitError>;

/// Git repository wrapper for translation projects
pub struct GitRepo {
    pub(crate) repo: Repository,
    path: PathBuf,
}

impl GitRepo {
    /// Initialize a new repository
    pub fn init(path: &Path) -> GitResult<Self> {
        if path.join(".git").exists() {
            return Err(GitError::AlreadyExists(path.to_path_buf()));
        }
        
        let repo = Repository::init(path)?;
        
        // Create initial commit
        {
            let sig = Signature::now("HouseCat", "housecat@local")?;
            let tree_id = repo.index()?.write_tree()?;
            let tree = repo.find_tree(tree_id)?;
            
            repo.commit(
                Some("HEAD"),
                &sig,
                &sig,
                "Initial commit",
                &tree,
                &[],
            )?;
        }

        Ok(Self {
            repo,
            path: path.to_path_buf(),
        })
    }

    /// Open an existing repository
    pub fn open(path: &Path) -> GitResult<Self> {
        let repo = Repository::open(path)?;
        Ok(Self {
            repo,
            path: path.to_path_buf(),
        })
    }

    /// Check if a path is a Git repository
    pub fn is_repo(path: &Path) -> bool {
        Repository::open(path).is_ok()
    }

    /// Get the repository path
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Stage all changes
    pub fn stage_all(&self) -> GitResult<()> {
        let mut index = self.repo.index()?;
        index.add_all(["*"].iter(), IndexAddOption::DEFAULT, None)?;
        index.write()?;
        Ok(())
    }

    /// Stage specific files
    pub fn stage_files(&self, paths: &[&Path]) -> GitResult<()> {
        let mut index = self.repo.index()?;
        for path in paths {
            index.add_path(path)?;
        }
        index.write()?;
        Ok(())
    }

    /// Check if there are uncommitted changes
    pub fn has_changes(&self) -> GitResult<bool> {
        let head = self.repo.head()?.peel_to_tree()?;
        let diff = self.repo.diff_tree_to_workdir_with_index(Some(&head), None)?;
        Ok(diff.deltas().count() > 0)
    }

    /// Get the current branch name
    pub fn current_branch(&self) -> GitResult<String> {
        let head = self.repo.head()?;
        let name = head.shorthand().unwrap_or("HEAD");
        Ok(name.to_string())
    }

    /// Get list of all branches
    pub fn list_branches(&self) -> GitResult<Vec<BranchInfo>> {
        let mut branches = Vec::new();
        
        for branch in self.repo.branches(Some(git2::BranchType::Local))? {
            let (branch, _) = branch?;
            let name = branch.name()?.unwrap_or("").to_string();
            let is_head = branch.is_head();
            
            let commit = branch.get().peel_to_commit()?;
            let commit_id = commit.id().to_string();
            let message = commit.message().unwrap_or("").to_string();
            
            branches.push(BranchInfo {
                name,
                is_head,
                commit_id,
                commit_message: message,
            });
        }
        
        Ok(branches)
    }

    /// Get the inner git2 repository (for advanced operations)
    pub fn inner(&self) -> &Repository {
        &self.repo
    }
}

/// Branch information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchInfo {
    pub name: String,
    pub is_head: bool,
    pub commit_id: String,
    pub commit_message: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_init_repo() {
        let dir = tempdir().unwrap();
        let repo = GitRepo::init(dir.path()).unwrap();
        assert!(GitRepo::is_repo(dir.path()));
        assert_eq!(repo.current_branch().unwrap(), "master");
    }

    #[test]
    fn test_open_repo() {
        let dir = tempdir().unwrap();
        GitRepo::init(dir.path()).unwrap();
        let repo = GitRepo::open(dir.path()).unwrap();
        assert!(repo.list_branches().unwrap().len() > 0);
    }
}
