//! Commit operations (checkpoints in HouseCat terminology)

use chrono::{DateTime, Utc};
use git2::{Signature, Oid, Time};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use super::{GitError, GitRepo, GitResult};

/// Branch colors for visualization (GitKraken-style)
const BRANCH_COLORS: &[&str] = &[
    "#4285F4", // Google Blue (primary/main)
    "#34A853", // Green
    "#FBBC04", // Yellow
    "#EA4335", // Red
    "#9C27B0", // Purple
    "#00BCD4", // Cyan
    "#FF9800", // Orange
    "#E91E63", // Pink
];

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

    /// Whether a checkpoint taken now would record anything: a file changed,
    /// added (untracked files count, as [`Self::create_checkpoint`] stages
    /// everything) or removed since HEAD. Reads only; the index is untouched.
    pub fn has_checkpointable_changes(&self) -> GitResult<bool> {
        let mut options = git2::StatusOptions::new();
        options
            .include_untracked(true)
            .recurse_untracked_dirs(true)
            .include_ignored(false);
        let statuses = self.repo.statuses(Some(&mut options))?;
        Ok(statuses.iter().any(|entry| entry.status() != git2::Status::CURRENT))
    }

    /// The id of the commit HEAD points at.
    pub fn head_commit_id(&self) -> GitResult<String> {
        Ok(self.repo.head()?.peel_to_commit()?.id().to_string())
    }

    /// Get commit history
    pub fn get_history(&self, max_count: Option<usize>) -> GitResult<Vec<CommitInfo>> {
        let mut revwalk = self.repo.revwalk()?;
        revwalk.push_head()?;
        revwalk.set_sorting(git2::Sort::TIME | git2::Sort::TOPOLOGICAL)?;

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
                timestamp: git_time_to_rfc3339(&commit.time()),
                parent_ids: commit.parent_ids().map(|id: git2::Oid| id.to_string()).collect(),
            });
        }

        Ok(commits)
    }

    /// Get a specific commit
    pub fn get_commit(&self, commit_id: &str) -> GitResult<CommitInfo> {
        let oid = Oid::from_str(commit_id)?;
        let commit = self.repo.find_commit(oid)?;

        let id = oid.to_string();
        let short_id = id[..7].to_string();
        let message = commit.message().unwrap_or("").to_string();
        let author = commit.author().name().unwrap_or("").to_string();
        let timestamp = git_time_to_rfc3339(&commit.time());
        let parent_ids: Vec<String> = commit.parent_ids().map(|id: git2::Oid| id.to_string()).collect();

        Ok(CommitInfo {
            id,
            short_id,
            message,
            author,
            timestamp,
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

        let parent = commit.parent(0)?;
        let _commit_tree = commit.tree()?;
        let parent_tree = parent.tree()?;

        self.repo.checkout_tree(
            parent_tree.as_object(),
            Some(git2::build::CheckoutBuilder::default().force()),
        )?;

        let message = format!("Revert \"{}\"", commit.message().unwrap_or("").lines().next().unwrap_or(""));
        self.create_checkpoint(&message)
    }

    /// Get the commit graph for visualization (GitKraken-style)
    pub fn get_commit_graph(&self, max_count: Option<usize>) -> GitResult<CommitGraph> {
        let commits = self.get_history(max_count)?;
        let branches = self.list_branches()?;
        let current_branch = self.current_branch()?;

        // Build branch tips map (commit_id -> branch_name)
        let mut branch_tips: HashMap<String, String> = HashMap::new();
        for branch in &branches {
            branch_tips.insert(branch.commit_id.clone(), branch.name.clone());
        }

        // Assign columns to commits for visualization
        // Simple algorithm: main branch is column 0, other branches get higher columns
        let mut commit_columns: HashMap<String, usize> = HashMap::new();
        let mut active_columns: Vec<Option<String>> = vec![None]; // Track which branch is in each column

        for commit in &commits {
            let _is_merge = commit.parent_ids.len() > 1;

            // Determine column for this commit
            let column = if let Some(branch_name) = branch_tips.get(&commit.id) {
                // This is a branch tip
                if branch_name == "master" || branch_name == "main" {
                    0
                } else {
                    // Find or allocate column for this branch
                    if let Some(col) = active_columns.iter().position(|b| b.as_ref() == Some(branch_name)) {
                        col
                    } else {
                        // Allocate new column
                        let col = active_columns.len();
                        active_columns.push(Some(branch_name.clone()));
                        col
                    }
                }
            } else if let Some(first_parent) = commit.parent_ids.first() {
                // Follow first parent's column
                commit_columns.get(first_parent).copied().unwrap_or(0)
            } else {
                0
            };

            commit_columns.insert(commit.id.clone(), column);
        }

        // Build graph nodes with visualization info
        let graph_nodes: Vec<VisualGraphNode> = commits
            .iter()
            
            .map(|commit| {
                let is_merge = commit.parent_ids.len() > 1;
                let column = *commit_columns.get(&commit.id).unwrap_or(&0);
                let branch_name = branch_tips.get(&commit.id).cloned();

                // Assign color based on column
                let color = BRANCH_COLORS[column % BRANCH_COLORS.len()].to_string();

                // Build connections to parents
                let connections: Vec<Connection> = commit.parent_ids.iter().map(|parent_id| {
                    let parent_col = *commit_columns.get(parent_id).unwrap_or(&0);
                    Connection {
                        from_column: column,
                        to_column: parent_col,
                        color: BRANCH_COLORS[parent_col % BRANCH_COLORS.len()].to_string(),
                    }
                }).collect();

                VisualGraphNode {
                    commit: commit.clone(),
                    column,
                    colors: vec![color],
                    branch_name,
                    is_merge,
                    connections,
                }
            })
            .collect();

        let visual_branches = self.list_visual_branches()?;

        Ok(CommitGraph {
            commits: graph_nodes,
            branches: visual_branches,
            current_branch,
        })
    }

    /// Branches with real divergence from the current HEAD.
    ///
    /// `ahead` counts commits on the branch that HEAD lacks; `behind` counts
    /// commits on HEAD that the branch lacks. The current branch is trivially
    /// 0/0 — it is the reference point.
    pub fn list_visual_branches(&self) -> GitResult<Vec<VisualBranchInfo>> {
        let branches = self.list_branches()?;
        let current_branch = self.current_branch()?;
        let head_oid = self.repo.head().ok().and_then(|h| h.target());

        Ok(branches
            .into_iter()
            .map(|b| {
                let (ahead, behind) = (|| {
                    let tip = Oid::from_str(&b.commit_id).ok()?;
                    let head = head_oid?;
                    self.repo.graph_ahead_behind(tip, head).ok()
                })()
                .unwrap_or((0, 0));
                VisualBranchInfo {
                    name: b.name.clone(),
                    is_current: b.name == current_branch,
                    commit_id: b.commit_id,
                    commit_message: b.commit_message,
                    ahead,
                    behind,
                }
            })
            .collect())
    }
}

/// Commit information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitInfo {
    pub id: String,
    pub short_id: String,
    pub message: String,
    pub author: String,
    pub timestamp: String, // RFC3339 format for frontend compatibility
    pub parent_ids: Vec<String>,
}

/// Commit graph for visualization (GitKraken-style)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitGraph {
    pub commits: Vec<VisualGraphNode>,
    pub branches: Vec<VisualBranchInfo>,
    pub current_branch: String,
}

/// Node in commit graph with visualization data
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisualGraphNode {
    pub commit: CommitInfo,
    pub column: usize,
    pub colors: Vec<String>,
    pub branch_name: Option<String>,
    pub is_merge: bool,
    pub connections: Vec<Connection>,
}

/// Connection between commits for drawing lines
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Connection {
    pub from_column: usize,
    pub to_column: usize,
    pub color: String,
}

/// Branch info for frontend visualization
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisualBranchInfo {
    pub name: String,
    pub is_current: bool,
    pub commit_id: String,
    pub commit_message: String,
    pub ahead: usize,
    pub behind: usize,
}

/// Legacy types for backwards compatibility
pub type GraphNode = VisualGraphNode;
pub type GraphEdge = Connection;

fn git_time_to_rfc3339(time: &Time) -> String {
    DateTime::from_timestamp(time.seconds(), 0)
        .unwrap_or_else(Utc::now)
        .to_rfc3339()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    use std::fs;

    #[test]
    fn test_list_visual_branches_reports_real_ahead_behind() {
        let dir = tempdir().unwrap();
        let repo = GitRepo::init(dir.path()).unwrap();

        fs::write(dir.path().join("a.txt"), "1").unwrap();
        repo.create_checkpoint("c1").unwrap();

        repo.create_branch("feature", "f").unwrap();
        repo.switch_branch("feature").unwrap();
        fs::write(dir.path().join("a.txt"), "2").unwrap();
        repo.create_checkpoint("c2").unwrap();
        fs::write(dir.path().join("b.txt"), "3").unwrap();
        repo.create_checkpoint("c3").unwrap();

        repo.switch_branch("master").unwrap();
        fs::write(dir.path().join("c.txt"), "4").unwrap();
        repo.create_checkpoint("c4").unwrap();

        let branches = repo.list_visual_branches().unwrap();

        let feature = branches.iter().find(|b| b.name == "feature").unwrap();
        assert!(!feature.is_current);
        assert_eq!(feature.ahead, 2);
        assert_eq!(feature.behind, 1);

        // Divergence is measured against HEAD, so the current branch is
        // trivially 0/0 — it is the reference point.
        let master = branches.iter().find(|b| b.name == "master").unwrap();
        assert!(master.is_current);
        assert_eq!(master.ahead, 0);
        assert_eq!(master.behind, 0);
    }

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
            fs::write(dir.path().join(format!("file{i}.txt")), format!("Content {i}")).unwrap();
            repo.create_checkpoint(&format!("Commit {i}")).unwrap();
        }
        
        let history = repo.get_history(Some(10)).unwrap();
        assert!(history.len() >= 5);
    }
}
