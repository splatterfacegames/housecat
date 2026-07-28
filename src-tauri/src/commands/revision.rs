//! Revision history commands
//!
//! Tauri commands for segment revision history management.

use serde::{Deserialize, Serialize};
use tauri::State;
use uuid::Uuid;

use housecat_core::db::{RevisionRepository, SegmentRevision, RevisionSourceType};

use super::AppState;

/// Diff result between two revisions
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevisionDiff {
    /// First revision (older)
    pub revision_a: SegmentRevision,
    /// Second revision (newer)
    pub revision_b: SegmentRevision,
    /// Diff operations (for UI rendering)
    pub operations: Vec<DiffOperation>,
    /// Summary statistics
    pub stats: DiffStats,
}

/// A single diff operation
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "text")]
pub enum DiffOperation {
    /// Text that is the same in both versions
    Equal(String),
    /// Text that was inserted in version B
    Insert(String),
    /// Text that was deleted from version A
    Delete(String),
}

/// Statistics about the diff
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffStats {
    /// Characters added
    pub chars_added: u32,
    /// Characters removed
    pub chars_removed: u32,
    /// Characters unchanged
    pub chars_unchanged: u32,
    /// Percentage similarity (0-100)
    pub similarity: f32,
}

/// Get all revisions for a segment
#[tauri::command]
pub async fn get_segment_history(
    state: State<'_, AppState>,
    segment_id: String,
) -> Result<Vec<SegmentRevision>, String> {
    let uuid = Uuid::parse_str(&segment_id).map_err(|e| e.to_string())?;
    let repo = RevisionRepository::new(&state.db);
    repo.get_revisions_for_segment(&uuid).map_err(|e| e.to_string())
}

/// Get a specific revision by ID
#[tauri::command]
pub async fn get_revision(
    state: State<'_, AppState>,
    revision_id: String,
) -> Result<Option<SegmentRevision>, String> {
    let uuid = Uuid::parse_str(&revision_id).map_err(|e| e.to_string())?;
    let repo = RevisionRepository::new(&state.db);
    repo.get_revision(&uuid).map_err(|e| e.to_string())
}

/// Get the latest revision for a segment
#[tauri::command]
pub async fn get_latest_revision(
    state: State<'_, AppState>,
    segment_id: String,
) -> Result<Option<SegmentRevision>, String> {
    let uuid = Uuid::parse_str(&segment_id).map_err(|e| e.to_string())?;
    let repo = RevisionRepository::new(&state.db);
    repo.get_latest_revision(&uuid).map_err(|e| e.to_string())
}

/// Get a diff between two revisions
#[tauri::command]
pub async fn get_revision_diff(
    state: State<'_, AppState>,
    revision_id_a: String,
    revision_id_b: String,
) -> Result<RevisionDiff, String> {
    let uuid_a = Uuid::parse_str(&revision_id_a).map_err(|e| e.to_string())?;
    let uuid_b = Uuid::parse_str(&revision_id_b).map_err(|e| e.to_string())?;

    let repo = RevisionRepository::new(&state.db);

    let revision_a = repo
        .get_revision(&uuid_a)
        .map_err(|e| e.to_string())?
        .ok_or("Revision A not found")?;

    let revision_b = repo
        .get_revision(&uuid_b)
        .map_err(|e| e.to_string())?
        .ok_or("Revision B not found")?;

    // Compute the diff
    let (operations, stats) = compute_diff(&revision_a.target_text, &revision_b.target_text);

    Ok(RevisionDiff {
        revision_a,
        revision_b,
        operations,
        stats,
    })
}

/// Get revision count for a segment
#[tauri::command]
pub async fn get_revision_count(
    state: State<'_, AppState>,
    segment_id: String,
) -> Result<u32, String> {
    let uuid = Uuid::parse_str(&segment_id).map_err(|e| e.to_string())?;
    let repo = RevisionRepository::new(&state.db);
    repo.get_revision_count(&uuid).map_err(|e| e.to_string())
}

/// Manually create a revision (for importing or restoring)
#[tauri::command]
pub async fn create_revision(
    state: State<'_, AppState>,
    segment_id: String,
    target_text: String,
    source_type: String,
    character_card_id: Option<String>,
    prompt_id: Option<String>,
    notes: Option<String>,
) -> Result<SegmentRevision, String> {
    let segment_uuid = Uuid::parse_str(&segment_id).map_err(|e| e.to_string())?;

    let source = match source_type.as_str() {
        "human" => RevisionSourceType::Human,
        "mt" => RevisionSourceType::Mt,
        "refinement" => RevisionSourceType::Refinement,
        "import" => RevisionSourceType::Import,
        _ => RevisionSourceType::Human,
    };

    let char_card_uuid = character_card_id
        .as_ref()
        .map(|id| Uuid::parse_str(id))
        .transpose()
        .map_err(|e| e.to_string())?;

    let prompt_uuid = prompt_id
        .as_ref()
        .map(|id| Uuid::parse_str(id))
        .transpose()
        .map_err(|e| e.to_string())?;

    let repo = RevisionRepository::new(&state.db);
    repo.create_revision(
        &segment_uuid,
        &target_text,
        source,
        char_card_uuid.as_ref(),
        prompt_uuid.as_ref(),
        notes.as_deref(),
    )
    .map_err(|e| e.to_string())
}

// =========================================================
// Diff algorithm implementation
// =========================================================

/// Compute diff operations and statistics between two strings
fn compute_diff(text_a: &str, text_b: &str) -> (Vec<DiffOperation>, DiffStats) {
    // Use a simple word-based diff for readability
    let words_a: Vec<&str> = text_a.split_whitespace().collect();
    let words_b: Vec<&str> = text_b.split_whitespace().collect();

    let lcs = longest_common_subsequence(&words_a, &words_b);
    let mut operations = Vec::new();

    let mut i = 0;
    let mut j = 0;
    let mut lcs_idx = 0;

    while i < words_a.len() || j < words_b.len() {
        if lcs_idx < lcs.len() {
            let (lcs_i, lcs_j) = lcs[lcs_idx];

            // Delete words from A that are before the LCS match
            if i < lcs_i {
                let deleted: Vec<&str> = words_a[i..lcs_i].to_vec();
                operations.push(DiffOperation::Delete(deleted.join(" ")));
                i = lcs_i;
            }

            // Insert words from B that are before the LCS match
            if j < lcs_j {
                let inserted: Vec<&str> = words_b[j..lcs_j].to_vec();
                operations.push(DiffOperation::Insert(inserted.join(" ")));
                j = lcs_j;
            }

            // Equal word at LCS position
            if i < words_a.len() && j < words_b.len() {
                operations.push(DiffOperation::Equal(words_a[i].to_string()));
                i += 1;
                j += 1;
                lcs_idx += 1;
            }
        } else {
            // After LCS is exhausted, handle remaining words
            if i < words_a.len() {
                let deleted: Vec<&str> = words_a[i..].to_vec();
                operations.push(DiffOperation::Delete(deleted.join(" ")));
                i = words_a.len();
            }
            if j < words_b.len() {
                let inserted: Vec<&str> = words_b[j..].to_vec();
                operations.push(DiffOperation::Insert(inserted.join(" ")));
                j = words_b.len();
            }
        }
    }

    // Merge consecutive operations of the same type
    let operations = merge_operations(operations);

    // Calculate statistics
    let mut chars_added = 0u32;
    let mut chars_removed = 0u32;
    let mut chars_unchanged = 0u32;

    for op in &operations {
        match op {
            DiffOperation::Equal(text) => chars_unchanged += text.chars().count() as u32,
            DiffOperation::Insert(text) => chars_added += text.chars().count() as u32,
            DiffOperation::Delete(text) => chars_removed += text.chars().count() as u32,
        }
    }

    let total = chars_added + chars_removed + chars_unchanged;
    let similarity = if total > 0 {
        (chars_unchanged as f32 / total as f32) * 100.0
    } else {
        100.0
    };

    let stats = DiffStats {
        chars_added,
        chars_removed,
        chars_unchanged,
        similarity,
    };

    (operations, stats)
}

/// Merge consecutive diff operations of the same type
fn merge_operations(operations: Vec<DiffOperation>) -> Vec<DiffOperation> {
    let mut merged = Vec::new();

    for op in operations {
        if let Some(last) = merged.last_mut() {
            match (last, &op) {
                (DiffOperation::Equal(ref mut a), DiffOperation::Equal(b)) => {
                    a.push(' ');
                    a.push_str(b);
                    continue;
                }
                (DiffOperation::Insert(ref mut a), DiffOperation::Insert(b)) => {
                    a.push(' ');
                    a.push_str(b);
                    continue;
                }
                (DiffOperation::Delete(ref mut a), DiffOperation::Delete(b)) => {
                    a.push(' ');
                    a.push_str(b);
                    continue;
                }
                _ => {}
            }
        }
        merged.push(op);
    }

    merged
}

/// Compute longest common subsequence indices
fn longest_common_subsequence<T: PartialEq>(a: &[T], b: &[T]) -> Vec<(usize, usize)> {
    let m = a.len();
    let n = b.len();

    if m == 0 || n == 0 {
        return Vec::new();
    }

    // Build LCS length table
    let mut dp = vec![vec![0usize; n + 1]; m + 1];

    for i in 1..=m {
        for j in 1..=n {
            if a[i - 1] == b[j - 1] {
                dp[i][j] = dp[i - 1][j - 1] + 1;
            } else {
                dp[i][j] = dp[i - 1][j].max(dp[i][j - 1]);
            }
        }
    }

    // Backtrack to find the actual LCS indices
    let mut result = Vec::new();
    let mut i = m;
    let mut j = n;

    while i > 0 && j > 0 {
        if a[i - 1] == b[j - 1] {
            result.push((i - 1, j - 1));
            i -= 1;
            j -= 1;
        } else if dp[i - 1][j] > dp[i][j - 1] {
            i -= 1;
        } else {
            j -= 1;
        }
    }

    result.reverse();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compute_diff_equal() {
        let (ops, stats) = compute_diff("hello world", "hello world");
        assert_eq!(stats.chars_added, 0);
        assert_eq!(stats.chars_removed, 0);
        assert_eq!(stats.similarity, 100.0);
    }

    #[test]
    fn test_compute_diff_insert() {
        let (ops, stats) = compute_diff("hello", "hello world");
        assert!(stats.chars_added > 0);
        assert_eq!(stats.chars_removed, 0);
    }

    #[test]
    fn test_compute_diff_delete() {
        let (ops, stats) = compute_diff("hello world", "hello");
        assert_eq!(stats.chars_added, 0);
        assert!(stats.chars_removed > 0);
    }

    #[test]
    fn test_compute_diff_mixed() {
        let (ops, stats) = compute_diff("the quick brown fox", "a quick red fox");
        assert!(stats.chars_added > 0);
        assert!(stats.chars_removed > 0);
        assert!(stats.chars_unchanged > 0);
    }

    #[test]
    fn test_lcs() {
        let a = vec!["a", "b", "c", "d"];
        let b = vec!["a", "x", "c", "y"];
        let lcs = longest_common_subsequence(&a, &b);
        assert_eq!(lcs, vec![(0, 0), (2, 2)]);
    }
}
