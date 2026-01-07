//! Commit operations (checkpoints in HouseCat terminology)

use chrono::{DateTime, Utc};
use git2::{Signature, Oid, Time};
use serde::{Deserialize, Serialize};

use super::{GitError, GitRepo, GitResult};

impl GitRepo {
    /// Create a checkpoint (commit)
    pub fn create_checkpoint(&self, message: &str) -> GitResult<String> {
        // Stage all changes first
        self.stage_all()?;

        let sig = Signature::now("HouseCat", "housecat@local")?;
        let tree_id = self.repo.index()?.write_tree()?;
        let tree = self.repo.find_tree(tree_id)?;

        let parent = self.repo.head()?.peel_to_commit()?;
        
        let commit_id = self.repo.commit(
            Some("HEAD"),
            &sig,
            &sig,
            message,
            &tree,
            &[&parent],
        )?;

        Ok(commit_id.to_string())
    }

    /// Get commit history
    pub fn get_history(&self, max_count: Option<usize>) -> GitResult<Vec<CommitInfo>> {
        let mut revwalk = self.repo.revwalk()?;
        revwalk.push_head()?;
        revwalk.set_sorting(git2::Sort::TIME)?;

        let limit = max_count.unwrap_or(100);
        let mut commits = Vec::new();

        for (i, oid) in revwalk.enumerate() {
            if i >= limit {
                break;
            }

            let oid = oid?;
            let commit = self.repo.find_commit(oid)?;
            
            commits.push(CommitInfo {
                id: oid.to_string(),
                short_id: oid.to_string()[..7].to_string(),
                message: commit.message().unwrap_or("").to_string(),
                author: commit.author().name().unwrap_or("").to_string(),
                time: git_time_to_datetime(&commit.time()),
                parent_ids: commit.parent_ids().map(|id: git2::Oid| id.to_string()).collect(),
            });
        }

        Ok(commits)
    }

    /// Get a specific commit
    pub fn get_commit(&self, commit_id: &str) -> GitResult<CommitInfo> {
        let oid = Oid::from_str(commit_id)?;
        let commit = self.repo.find_commit(oid)?;

        // Extract values before constructing result to avoid lifetime issues
        let id = oid.to_string();
        let short_id = id[..7].to_string();
        let message = commit.message().unwrap_or("").to_string();
        let author = commit.author().name().unwrap_or("").to_string();
        let time = git_time_to_datetime(&commit.time());
        let parent_ids: Vec<String> = commit.parent_ids().map(|id: git2::Oid| id.to_string()).collect();

        Ok(CommitInfo {
            id,
            short_id,
            message,
            author,
            time,
            parent_ids,
        })
    }

    /// Rollback to a specific commit
    pub fn rollback_to(&self, commit_id: &str) -> GitResult<()> {
        if self.has_changes()? {
            return Err(GitError::InvalidOperation(
                "Cannot rollback with uncommitted changes".to_string()
            ));
        }

        let oid = Oid::from_str(commit_id)?;
        let commit = self.repo.find_commit(oid)?;
        
        self.repo.reset(commit.as_object(), git2::ResetType::Hard, None)?;
        
        Ok(())
    }

    /// Revert a specific commit (creates new commit undoing changes)
    pub fn revert_commit(&self, commit_id: &str) -> GitResult<String> {
        let oid = Oid::from_str(commit_id)?;
        let commit = self.repo.find_commit(oid)?;
        
        // Get parent commit
        let parent = commit.parent(0)?;
        
        // Create reverse diff
        let _commit_tree = commit.tree()?;
        let parent_tree = parent.tree()?;
        
        // Checkout parent tree for the reverted files
        self.repo.checkout_tree(
            parent_tree.as_object(),
            Some(git2::build::CheckoutBuilder::default().force()),
        )?;

        // Commit the revert
        let message = format!("Revert \"{}\"", commit.message().unwrap_or("").lines().next().unwrap_or(""));
        self.create_checkpoint(&message)
    }

    /// Get the commit graph for visualization
    pub fn get_commit_graph(&self, max_count: Option<usize>) -> GitResult<CommitGraph> {
        let commits = self.get_history(max_count)?;
        let branches = self.list_branches()?;

        // Build branch tips map
        let mut branch_tips = std::collections::HashMap::new();
        for branch in &branches {
            branch_tips.insert(branch.commit_id.clone(), branch.name.clone());
        }

        // Build graph nodes
        let nodes: Vec<GraphNode> = commits
            .iter()
            .enumerate()
            .map(|(row, commit)| {
                let branch_name = branch_tips.get(&commit.id).cloned();
                GraphNode {
                    id: commit.id.clone(),
                    short_id: commit.short_id.clone(),
                    message: commit.message.lines().next().unwrap_or("").to_string(),
                    author: commit.author.clone(),
                    time: commit.time,
                    parent_ids: commit.parent_ids.clone(),
                    branch_name,
                    row,
                    column: 0, // Calculated below
                }
            })
            .collect();

        // Build edges
        let mut edges = Vec::new();
        for node in &nodes {
            for parent_id in &node.parent_ids {
                if let Some(parent_idx) = nodes.iter().position(|n| &n.id == parent_id) {
                    edges.push(GraphEdge {
                        from_id: node.id.clone(),
                        to_id: parent_id.clone(),
                        from_row: node.row,
                        to_row: parent_idx,
                    });
                }
            }
        }

        Ok(CommitGraph { nodes, edges })
    }
}

/// Commit information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitInfo {
    pub id: String,
    pub short_id: String,
    pub message: String,
    pub author: String,
    pub time: DateTime<Utc>,
    pub parent_ids: Vec<String>,
}

/// Commit graph for visualization
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitGraph {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

/// Node in commit graph
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphNode {
    pub id: String,
    pub short_id: String,
    pub message: String,
    pub author: String,
    pub time: DateTime<Utc>,
    pub parent_ids: Vec<String>,
    pub branch_name: Option<String>,
    pub row: usize,
    pub column: usize,
}

/// Edge in commit graph
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphEdge {
    pub from_id: String,
    pub to_id: String,
    pub from_row: usize,
    pub to_row: usize,
}

fn git_time_to_datetime(time: &Time) -> DateTime<Utc> {
    DateTime::from_timestamp(time.seconds(), 0)
        .unwrap_or_else(|| Utc::now())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    use std::fs;

    #[test]
    fn test_create_checkpoint() {
        let dir = tempdir().unwrap();
        let repo = GitRepo::init(dir.path()).unwrap();
        
        fs::write(dir.path().join("test.txt"), "Hello").unwrap();
        
        let commit_id = repo.create_checkpoint("Test commit").unwrap();
        assert!(!commit_id.is_empty());
        
        let history = repo.get_history(None).unwrap();
        assert!(history.iter().any(|c| c.message.contains("Test commit")));
    }

    #[test]
    fn test_get_history() {
        let dir = tempdir().unwrap();
        let repo = GitRepo::init(dir.path()).unwrap();
        
        for i in 0..5 {
            fs::write(dir.path().join(format!("file{}.txt", i)), format!("Content {}", i)).unwrap();
            repo.create_checkpoint(&format!("Commit {}", i)).unwrap();
        }
        
        let history = repo.get_history(Some(10)).unwrap();
        assert!(history.len() >= 5);
    }
}
