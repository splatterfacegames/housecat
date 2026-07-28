//! Git/version control commands

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::State;
use uuid::Uuid;

use housecat_core::db::{ProjectRepository, SegmentRepository};
use housecat_core::git::{BranchInfo, CommitGraph, CommitInfo, ExtensionAnalysis, GitRepo, GitFileChange, MergeResult, UntrackedFile, VersionDiff};
use housecat_core::models::{FileFormat, SegmentStatus};
use housecat_core::parser::{
    BilingualParser, ParsedSegment, XliffParser, SdlXliffParser,
    JsonI18nParser, SrtParser, VttParser, PoParser, YamlParser,
    detect_format,
};

use super::AppState;

/// A segment change with diff information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SegmentChange {
    pub segment_id: String,
    pub file_id: String,
    pub filename: String,
    pub segment_index: u32,
    pub original_id: Option<String>,
    pub source: String,
    pub old_target: String,
    pub new_target: String,
    pub staged: bool,
}

/// A segment-level diff entry for file comparison
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SegmentDiff {
    pub index: usize,
    pub original_id: Option<String>,
    pub source: String,
    pub old_target: String,
    pub new_target: String,
    pub change_type: String, // "modified", "added", "deleted"
}

/// File diff result with segment-level changes
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileDiff {
    pub path: String,
    pub filename: String,
    pub segments: Vec<SegmentDiff>,
    pub total_changes: usize,
    /// Raw text diff for files that don't support segment-level diffs
    pub raw_diff: Option<String>,
}

/// Summary of uncommitted changes
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangeSummary {
    pub changes: Vec<SegmentChange>,
    pub files_changed: usize,
    pub segments_changed: usize,
}

#[tauri::command]
pub async fn git_init(path: String) -> Result<(), String> {
    GitRepo::init(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn git_is_repo(path: String) -> Result<bool, String> {
    Ok(GitRepo::is_repo(&PathBuf::from(&path)))
}

/// Get working tree changes (uncommitted file changes from git's perspective)
#[tauri::command]
pub async fn git_get_working_changes(path: String) -> Result<Vec<GitFileChange>, String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.get_changed_files().map_err(|e| e.to_string())
}

/// Get segment-level diff for a specific file (comparing HEAD to working tree)
/// Falls back to raw text diff for unsupported file types
#[tauri::command]
pub async fn git_get_file_diff(repo_path: String, file_path: String) -> Result<FileDiff, String> {
    let repo_path = PathBuf::from(&repo_path);
    let file_rel_path = file_path.clone();
    let full_path = repo_path.join(&file_path);

    // Determine file format
    let format = FileFormat::from_path(&full_path);

    // Get current working tree content
    let current_content = std::fs::read_to_string(&full_path)
        .map_err(|e| format!("Failed to read current file: {}", e))?;

    // Get HEAD content from git
    let repo = GitRepo::open(&repo_path).map_err(|e| e.to_string())?;
    let head_content = repo.get_file_at_head(&file_rel_path)
        .map_err(|e| e.to_string())?;

    let filename = full_path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&file_path)
        .to_string();

    // Try to parse as segments first
    let current_segments_result = parse_content_segments(&current_content, &format);
    let head_segments_result = if let Some(ref content) = head_content {
        parse_content_segments(content, &format)
    } else {
        Ok(Vec::new())
    };

    // If both parse successfully, do segment-level diff
    if let (Ok(current_segments), Ok(head_segments)) = (current_segments_result, head_segments_result) {
        // Build maps for comparison
        let mut head_map: HashMap<String, (usize, &ParsedSegment)> = HashMap::new();
        for (idx, seg) in head_segments.iter().enumerate() {
            let key = seg.id.clone().unwrap_or_else(|| idx.to_string());
            head_map.insert(key, (idx, seg));
        }

        let mut current_map: HashMap<String, (usize, &ParsedSegment)> = HashMap::new();
        for (idx, seg) in current_segments.iter().enumerate() {
            let key = seg.id.clone().unwrap_or_else(|| idx.to_string());
            current_map.insert(key, (idx, seg));
        }

        // Find differences
        let mut diffs = Vec::new();

        // Check current segments against HEAD
        for (key, (idx, current_seg)) in &current_map {
            if let Some((_, head_seg)) = head_map.get(key) {
                // Segment exists in both - check if modified
                if current_seg.target != head_seg.target {
                    diffs.push(SegmentDiff {
                        index: *idx,
                        original_id: current_seg.id.clone(),
                        source: current_seg.source.clone(),
                        old_target: head_seg.target.clone(),
                        new_target: current_seg.target.clone(),
                        change_type: "modified".to_string(),
                    });
                }
            } else {
                // Segment only in current (added)
                diffs.push(SegmentDiff {
                    index: *idx,
                    original_id: current_seg.id.clone(),
                    source: current_seg.source.clone(),
                    old_target: String::new(),
                    new_target: current_seg.target.clone(),
                    change_type: "added".to_string(),
                });
            }
        }

        // Check for deleted segments (in HEAD but not in current)
        for (key, (idx, head_seg)) in &head_map {
            if !current_map.contains_key(key) {
                diffs.push(SegmentDiff {
                    index: *idx,
                    original_id: head_seg.id.clone(),
                    source: head_seg.source.clone(),
                    old_target: head_seg.target.clone(),
                    new_target: String::new(),
                    change_type: "deleted".to_string(),
                });
            }
        }

        // Sort by index
        diffs.sort_by_key(|d| d.index);

        let total_changes = diffs.len();

        Ok(FileDiff {
            path: file_path,
            filename,
            segments: diffs,
            total_changes,
            raw_diff: None,
        })
    } else {
        // Fall back to raw text diff for unsupported formats
        let raw_diff = generate_raw_diff(head_content.as_deref(), &current_content);
        let line_changes = raw_diff.lines().filter(|l| l.starts_with('+') || l.starts_with('-')).count();

        Ok(FileDiff {
            path: file_path,
            filename,
            segments: Vec::new(),
            total_changes: line_changes,
            raw_diff: Some(raw_diff),
        })
    }
}

#[tauri::command]
pub async fn git_create_checkpoint(path: String, message: String) -> Result<String, String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.create_checkpoint(&message).map_err(|e| e.to_string())
}

/// Create a checkpoint with only selected files
#[tauri::command]
pub async fn git_create_checkpoint_selected(path: String, message: String, file_paths: Vec<String>) -> Result<String, String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    let paths: Vec<&str> = file_paths.iter().map(|s| s.as_str()).collect();
    repo.create_checkpoint_selected(&message, &paths).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn git_get_history(path: String, max_count: Option<usize>) -> Result<Vec<CommitInfo>, String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.get_history(max_count).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn git_get_commit_graph(path: String, max_count: Option<usize>) -> Result<CommitGraph, String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.get_commit_graph(max_count).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn git_list_branches(path: String) -> Result<Vec<BranchInfo>, String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.list_branches().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn git_current_branch(path: String) -> Result<String, String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.current_branch().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn git_create_branch(path: String, name: String, message: String) -> Result<(), String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.create_branch(&name, &message).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn git_switch_branch(path: String, name: String) -> Result<(), String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.switch_branch(&name).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn git_merge_branch(path: String, branch_name: String) -> Result<String, String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    let result = repo.merge_branch(&branch_name).map_err(|e| e.to_string())?;
    
    Ok(match result {
        MergeResult::UpToDate => "up_to_date".to_string(),
        MergeResult::FastForward => "fast_forward".to_string(),
        MergeResult::Merged => "merged".to_string(),
        MergeResult::Conflict => "conflict".to_string(),
    })
}

#[tauri::command]
pub async fn git_delete_branch(path: String, name: String) -> Result<(), String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.delete_branch(&name).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn git_rollback_to(path: String, commit_id: String) -> Result<(), String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.rollback_to(&commit_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn git_compare(path: String, from_ref: String, to_ref: String) -> Result<VersionDiff, String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.compare(&from_ref, &to_ref).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn git_has_changes(path: String) -> Result<bool, String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.has_changes().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn git_analyze_extensions(path: String) -> Result<Vec<ExtensionAnalysis>, String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.analyze_untracked_extensions().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn git_track_extension_lfs(path: String, extension: String) -> Result<(), String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.track_extension_with_lfs(&extension).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn git_track_extension_text(path: String, extension: String) -> Result<(), String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.track_extension_as_text(&extension).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn git_is_lfs_available() -> Result<bool, String> {
    Ok(GitRepo::is_lfs_available())
}

#[tauri::command]
pub async fn git_get_untracked_files(path: String) -> Result<Vec<UntrackedFile>, String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.get_untracked_files().map_err(|e| e.to_string())
}

// =========================================================
// Translation Commit Flow Commands
// =========================================================

/// Get uncommitted translation changes by comparing DB state vs file state
#[tauri::command]
pub async fn git_get_uncommitted_changes(
    project_id: String,
    state: State<'_, AppState>,
) -> Result<ChangeSummary, String> {
    let project_uuid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;

    let project_repo = ProjectRepository::new(&state.db);
    let segment_repo = SegmentRepository::new(&state.db);

    // Get project and its path
    let project = project_repo.get_project(&project_uuid)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Project not found".to_string())?;

    let project_path = PathBuf::from(&project.path);

    // Get all files in project
    let files = project_repo.list_files(&project_uuid)
        .map_err(|e| e.to_string())?;

    let mut changes = Vec::new();
    let mut files_with_changes = HashSet::new();

    for file in files {
        // Get DB segments for this file
        let db_segments = segment_repo.list_segments_by_file(&file.id)
            .map_err(|e| e.to_string())?;

        // Parse the actual file from disk
        let file_path = project_path.join(&file.relative_path);
        if !file_path.exists() {
            continue;
        }

        let file_segments = parse_file_segments(&file_path, &file.format)?;

        // Build a map of file segment targets by original_id or index
        let mut file_targets: HashMap<String, String> = HashMap::new();
        for (idx, seg) in file_segments.iter().enumerate() {
            let key = seg.id.clone().unwrap_or_else(|| idx.to_string());
            file_targets.insert(key, seg.target.clone());
        }

        // Compare each DB segment with file segment
        for db_seg in db_segments {
            let key = db_seg.metadata.original_id.clone()
                .unwrap_or_else(|| db_seg.index.to_string());

            let file_target = file_targets.get(&key).cloned().unwrap_or_default();

            // Check if target differs
            if db_seg.target != file_target {
                files_with_changes.insert(file.id.to_string());

                changes.push(SegmentChange {
                    segment_id: db_seg.id.to_string(),
                    file_id: file.id.to_string(),
                    filename: file.filename.clone(),
                    segment_index: db_seg.index,
                    original_id: db_seg.metadata.original_id.clone(),
                    source: db_seg.source.clone(),
                    old_target: file_target,
                    new_target: db_seg.target.clone(),
                    staged: db_seg.staged,
                });
            }
        }
    }

    let segments_changed = changes.len();

    Ok(ChangeSummary {
        changes,
        files_changed: files_with_changes.len(),
        segments_changed,
    })
}

/// Stage segments for commit
#[tauri::command]
pub async fn git_stage_segments(
    segment_ids: Vec<String>,
    state: State<'_, AppState>,
) -> Result<usize, String> {
    let uuids: Vec<Uuid> = segment_ids
        .iter()
        .map(|s| Uuid::parse_str(s))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    let segment_repo = SegmentRepository::new(&state.db);

    segment_repo.stage_segments(&uuids)
        .map_err(|e| e.to_string())
}

/// Unstage segments
#[tauri::command]
pub async fn git_unstage_segments(
    segment_ids: Vec<String>,
    state: State<'_, AppState>,
) -> Result<usize, String> {
    let uuids: Vec<Uuid> = segment_ids
        .iter()
        .map(|s| Uuid::parse_str(s))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    let segment_repo = SegmentRepository::new(&state.db);

    segment_repo.unstage_segments(&uuids)
        .map_err(|e| e.to_string())
}

/// Get staged segments for a project
#[tauri::command]
pub async fn git_get_staged_segments(
    project_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<SegmentChange>, String> {
    let project_uuid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;

    let project_repo = ProjectRepository::new(&state.db);
    let segment_repo = SegmentRepository::new(&state.db);

    // Get project and its path
    let project = project_repo.get_project(&project_uuid)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Project not found".to_string())?;

    let project_path = PathBuf::from(&project.path);

    // Get all files in project (for filename lookup)
    let files = project_repo.list_files(&project_uuid)
        .map_err(|e| e.to_string())?;
    let file_map: HashMap<Uuid, _> = files.iter()
        .map(|f| (f.id, f))
        .collect();

    // Get staged segments
    let staged = segment_repo.get_staged_segments(&project_uuid)
        .map_err(|e| e.to_string())?;

    let mut changes = Vec::new();

    // Cache file segments
    let mut file_cache: HashMap<Uuid, HashMap<String, String>> = HashMap::new();

    for seg in staged {
        // Get file info
        let file = file_map.get(&seg.file_id)
            .ok_or_else(|| "File not found".to_string())?;

        // Parse file if not cached
        if !file_cache.contains_key(&seg.file_id) {
            let file_path = project_path.join(&file.relative_path);
            if file_path.exists() {
                let file_segments = parse_file_segments(&file_path, &file.format)?;
                let mut targets = HashMap::new();
                for (idx, fs) in file_segments.iter().enumerate() {
                    let key = fs.id.clone().unwrap_or_else(|| idx.to_string());
                    targets.insert(key, fs.target.clone());
                }
                file_cache.insert(seg.file_id, targets);
            }
        }

        let key = seg.metadata.original_id.clone()
            .unwrap_or_else(|| seg.index.to_string());

        let old_target = file_cache.get(&seg.file_id)
            .and_then(|m| m.get(&key))
            .cloned()
            .unwrap_or_default();

        changes.push(SegmentChange {
            segment_id: seg.id.to_string(),
            file_id: seg.file_id.to_string(),
            filename: file.filename.clone(),
            segment_index: seg.index,
            original_id: seg.metadata.original_id.clone(),
            source: seg.source,
            old_target,
            new_target: seg.target,
            staged: true,
        });
    }

    Ok(changes)
}

/// Commit staged translation changes
/// This exports staged segments to their files and creates a git commit
#[tauri::command]
pub async fn git_commit_translation_changes(
    project_id: String,
    message: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let project_uuid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;

    let project_repo = ProjectRepository::new(&state.db);
    let segment_repo = SegmentRepository::new(&state.db);

    // Get project
    let project = project_repo.get_project(&project_uuid)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Project not found".to_string())?;

    let project_path = PathBuf::from(&project.path);

    // Get all files
    let files = project_repo.list_files(&project_uuid)
        .map_err(|e| e.to_string())?;
    let file_map: HashMap<Uuid, _> = files.iter()
        .map(|f| (f.id, f))
        .collect();

    // Get staged segments
    let staged_segments = segment_repo.get_staged_segments(&project_uuid)
        .map_err(|e| e.to_string())?;

    if staged_segments.is_empty() {
        return Err("No staged changes to commit".to_string());
    }

    // Group staged segments by file
    let mut segments_by_file: HashMap<Uuid, Vec<_>> = HashMap::new();
    for seg in staged_segments {
        segments_by_file.entry(seg.file_id).or_default().push(seg);
    }

    // Export each file
    for (file_id, segments) in &segments_by_file {
        let file = file_map.get(file_id)
            .ok_or_else(|| "File not found".to_string())?;

        let file_path = project_path.join(&file.relative_path);

        match file.format {
            FileFormat::Xliff | FileFormat::Xliff2 | FileFormat::SdlXliff => {
                // Targeted in-place update preserves the original XLIFF structure
                export_segments_to_file(&file_path, &file.format, segments)?;
            }
            _ => {
                // Other formats: rewrite the whole file from all DB segments
                let all_segments = segment_repo.list_segments_by_file(file_id)
                    .map_err(|e| e.to_string())?;
                let parsed = housecat_core::parser::segments_to_parsed_file(
                    &all_segments, file.format, &file.filename,
                );
                housecat_core::parser::write_file_by_format(&file_path, &parsed)
                    .map_err(|e| e.to_string())?;
            }
        }
    }

    // Create git commit
    let repo = GitRepo::open(&project_path).map_err(|e| e.to_string())?;

    // Stage all modified files
    for file_id in segments_by_file.keys() {
        if let Some(file) = file_map.get(file_id) {
            let abs_path = project_path.join(&file.relative_path);
            repo.stage_file(&abs_path).map_err(|e| e.to_string())?;
        }
    }

    // Create commit
    let commit_id = repo.create_checkpoint(&message).map_err(|e| e.to_string())?;

    // Clear staged flags
    segment_repo.clear_staged(&project_uuid).map_err(|e| e.to_string())?;

    Ok(commit_id)
}

// =========================================================
// Helper Functions
// =========================================================

/// Generate a unified diff between two text contents
fn generate_raw_diff(old_content: Option<&str>, new_content: &str) -> String {
    use std::fmt::Write;

    let old_lines: Vec<&str> = old_content.map(|c| c.lines().collect()).unwrap_or_default();
    let new_lines: Vec<&str> = new_content.lines().collect();

    // Simple line-by-line diff using longest common subsequence approach
    let mut result = String::new();

    // For new files (no HEAD content)
    if old_content.is_none() {
        writeln!(result, "@@ -0,0 +1,{} @@ (new file)", new_lines.len()).ok();
        for line in &new_lines {
            writeln!(result, "+{}", line).ok();
        }
        return result;
    }

    // Use a simple diff algorithm
    let old_len = old_lines.len();
    let new_len = new_lines.len();

    // Build LCS table
    let mut lcs = vec![vec![0usize; new_len + 1]; old_len + 1];
    for i in 1..=old_len {
        for j in 1..=new_len {
            if old_lines[i - 1] == new_lines[j - 1] {
                lcs[i][j] = lcs[i - 1][j - 1] + 1;
            } else {
                lcs[i][j] = lcs[i - 1][j].max(lcs[i][j - 1]);
            }
        }
    }

    // Backtrack to generate diff
    let mut diff_lines: Vec<(char, &str)> = Vec::new();
    let mut i = old_len;
    let mut j = new_len;

    while i > 0 || j > 0 {
        if i > 0 && j > 0 && old_lines[i - 1] == new_lines[j - 1] {
            diff_lines.push((' ', old_lines[i - 1]));
            i -= 1;
            j -= 1;
        } else if j > 0 && (i == 0 || lcs[i][j - 1] >= lcs[i - 1][j]) {
            diff_lines.push(('+', new_lines[j - 1]));
            j -= 1;
        } else if i > 0 {
            diff_lines.push(('-', old_lines[i - 1]));
            i -= 1;
        }
    }

    diff_lines.reverse();

    // Group into hunks with context
    let context_lines = 3;
    let mut in_hunk = false;
    let mut context_countdown = 0;
    let mut hunks: Vec<(usize, usize, Vec<(char, &str)>)> = Vec::new();
    let mut current_hunk: Vec<(char, &str)> = Vec::new();
    let mut hunk_old_start = 0;
    let mut hunk_new_start = 0;

    for (idx, (op, line)) in diff_lines.iter().enumerate() {
        if *op != ' ' {
            // Start or continue hunk
            if !in_hunk {
                in_hunk = true;
                let hunk_start = idx.saturating_sub(context_lines);
                hunk_old_start = diff_lines[..hunk_start].iter().filter(|(o, _)| *o != '+').count() + 1;
                hunk_new_start = diff_lines[..hunk_start].iter().filter(|(o, _)| *o != '-').count() + 1;
                // Add leading context
                for i in hunk_start..idx {
                    current_hunk.push(diff_lines[i]);
                }
            }
            current_hunk.push((*op, line));
            context_countdown = context_lines;
        } else if in_hunk {
            current_hunk.push((*op, line));
            context_countdown -= 1;
            if context_countdown == 0 {
                // End hunk
                hunks.push((hunk_old_start, hunk_new_start, std::mem::take(&mut current_hunk)));
                in_hunk = false;
            }
        }
    }

    // Don't forget trailing hunk
    if in_hunk && !current_hunk.is_empty() {
        hunks.push((hunk_old_start, hunk_new_start, current_hunk));
    }

    // Format output
    for (old_start, new_start, hunk) in hunks {
        let old_count = hunk.iter().filter(|(o, _)| *o != '+').count();
        let new_count = hunk.iter().filter(|(o, _)| *o != '-').count();
        writeln!(result, "@@ -{},{} +{},{} @@", old_start, old_count, new_start, new_count).ok();
        for (op, line) in hunk {
            writeln!(result, "{}{}", op, line).ok();
        }
    }

    result
}

/// Parse content string into segments based on format
fn parse_content_segments(content: &str, format: &FileFormat) -> Result<Vec<ParsedSegment>, String> {
    let data = content.as_bytes();
    match format {
        FileFormat::Xliff | FileFormat::Xliff2 => {
            let parser = XliffParser::new();
            let parsed = parser.parse_bytes(data).map_err(|e| e.to_string())?;
            Ok(parsed.segments)
        }
        FileFormat::SdlXliff => {
            let parser = SdlXliffParser::new();
            let parsed = parser.parse_bytes(data).map_err(|e| e.to_string())?;
            Ok(parsed.segments)
        }
        _ => Err(format!("Unsupported format for diff: {:?}", format)),
    }
}

/// Parse file segments based on format
fn parse_file_segments(path: &PathBuf, format: &FileFormat) -> Result<Vec<ParsedSegment>, String> {
    match format {
        FileFormat::Xliff | FileFormat::Xliff2 => {
            let parser = XliffParser::new();
            let parsed = parser.parse_file(path).map_err(|e| e.to_string())?;
            Ok(parsed.segments)
        }
        FileFormat::SdlXliff => {
            let parser = SdlXliffParser::new();
            let parsed = parser.parse_file(path).map_err(|e| e.to_string())?;
            Ok(parsed.segments)
        }
        _ => Err(format!("Unsupported format for commit: {:?}", format)),
    }
}

/// Export segments to file (update targets in place)
fn export_segments_to_file(
    path: &PathBuf,
    format: &FileFormat,
    segments: &[housecat_core::models::Segment],
) -> Result<(), String> {

    // Read current file
    let content = std::fs::read_to_string(path)
        .map_err(|e| format!("Failed to read file: {}", e))?;

    // Build a map of segment updates by original_id
    let mut updates: HashMap<String, &str> = HashMap::new();
    for seg in segments {
        let key = seg.metadata.original_id.clone()
            .unwrap_or_else(|| seg.index.to_string());
        updates.insert(key, &seg.target);
    }

    // For XLIFF, we need to update target elements
    // This is a simplified in-place update using regex
    let updated_content = match format {
        FileFormat::Xliff | FileFormat::Xliff2 | FileFormat::SdlXliff => {
            update_xliff_targets(&content, &updates)?
        }
        _ => return Err(format!("Unsupported format for export: {:?}", format)),
    };

    // Write back
    std::fs::write(path, updated_content)
        .map_err(|e| format!("Failed to write file: {}", e))?;

    Ok(())
}

/// Update target elements in XLIFF content
fn update_xliff_targets(content: &str, updates: &HashMap<String, &str>) -> Result<String, String> {
    use quick_xml::events::{Event, BytesText};
    use quick_xml::reader::Reader;
    use quick_xml::writer::Writer;
    use std::io::Cursor;

    let mut reader = Reader::from_str(content);
    reader.config_mut().trim_text(false);

    let mut writer = Writer::new(Cursor::new(Vec::new()));

    let mut buf = Vec::new();
    let mut current_unit_id: Option<String> = None;
    let mut in_target = false;
    let mut skip_target_content = false;
    let mut pending_target: Option<&str> = None;

    // Detect XLIFF version for proper element handling
    let _is_xliff_2 = content.contains("urn:oasis:names:tc:xliff:document:2");

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let name = e.name();
                let name_str = String::from_utf8_lossy(name.as_ref());

                // Track unit/trans-unit ID
                if name_str == "unit" || name_str == "trans-unit" {
                    for attr in e.attributes().flatten() {
                        if attr.key.as_ref() == b"id" {
                            current_unit_id = Some(String::from_utf8_lossy(&attr.value).to_string());
                        }
                    }
                }

                // Check if we need to update target
                if name_str == "target" {
                    in_target = true;
                    if let Some(ref id) = current_unit_id {
                        if let Some(new_target) = updates.get(id) {
                            skip_target_content = true;
                            pending_target = Some(*new_target);
                        }
                    }
                }

                // Write the start tag
                writer.write_event(Event::Start(e.clone()))
                    .map_err(|e| e.to_string())?;

                // If we have a pending target update, write it now
                if skip_target_content {
                    if let Some(target) = pending_target.take() {
                        writer.write_event(Event::Text(BytesText::new(target)))
                            .map_err(|e| e.to_string())?;
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                let name = e.name();
                let name_str = String::from_utf8_lossy(name.as_ref());

                if name_str == "target" {
                    in_target = false;
                    skip_target_content = false;
                }
                if name_str == "unit" || name_str == "trans-unit" {
                    current_unit_id = None;
                }

                writer.write_event(Event::End(e.clone()))
                    .map_err(|e| e.to_string())?;
            }
            Ok(Event::Text(ref e)) => {
                // Skip text content inside target if we're replacing it
                if in_target && skip_target_content {
                    // Already wrote the new content, skip original
                } else {
                    writer.write_event(Event::Text(e.clone()))
                        .map_err(|e| e.to_string())?;
                }
            }
            Ok(Event::Empty(ref e)) => {
                writer.write_event(Event::Empty(e.clone()))
                    .map_err(|e| e.to_string())?;
            }
            Ok(Event::Decl(ref e)) => {
                writer.write_event(Event::Decl(e.clone()))
                    .map_err(|e| e.to_string())?;
            }
            Ok(Event::Comment(ref e)) => {
                writer.write_event(Event::Comment(e.clone()))
                    .map_err(|e| e.to_string())?;
            }
            Ok(Event::CData(ref e)) => {
                writer.write_event(Event::CData(e.clone()))
                    .map_err(|e| e.to_string())?;
            }
            Ok(Event::PI(ref e)) => {
                writer.write_event(Event::PI(e.clone()))
                    .map_err(|e| e.to_string())?;
            }
            Ok(Event::DocType(ref e)) => {
                writer.write_event(Event::DocType(e.clone()))
                    .map_err(|e| e.to_string())?;
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML error: {:?}", e)),
        }
        buf.clear();
    }

    let result = writer.into_inner().into_inner();
    String::from_utf8(result).map_err(|e| e.to_string())
}

/// A translation extracted from git history
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoricalTranslation {
    /// Original segment ID if available
    pub original_id: Option<String>,
    /// Source text (used for matching)
    pub source: String,
    /// Target translation from history
    pub target: String,
    /// Index in the original file
    pub index: usize,
}

/// Result of extracting translations from history
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractedTranslations {
    /// Commit hash the translations were extracted from
    pub commit_id: String,
    /// File path
    pub file_path: String,
    /// Extracted translations
    pub translations: Vec<HistoricalTranslation>,
    /// Total segments in the historical file
    pub total_segments: usize,
    /// Segments with non-empty translations
    pub translated_segments: usize,
}

/// Extract translations from a file at a specific commit
#[tauri::command]
pub async fn git_extract_translations(
    state: State<'_, AppState>,
    project_id: String,
    commit_id: String,
    file_path: String,
) -> Result<ExtractedTranslations, String> {
    let project_uuid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;

    let project_repo = ProjectRepository::new(&state.db);
    let project = project_repo.get_project(&project_uuid)
        .map_err(|e| e.to_string())?
        .ok_or("Project not found")?;

    let repo = GitRepo::open(&PathBuf::from(&project.path))
        .map_err(|e| e.to_string())?;

    // Get file content at the specified commit
    let content = repo.get_file_at_commit(&commit_id, &file_path)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("File not found at commit {}", commit_id))?;

    // Detect format and parse
    let path = PathBuf::from(&file_path);
    let format = detect_format(&path);

    let segments = parse_content_by_format(&content, format)?;

    let total_segments = segments.len();
    let translated_segments = segments.iter().filter(|s| !s.target.is_empty()).count();

    let translations: Vec<HistoricalTranslation> = segments
        .into_iter()
        .enumerate()
        .filter(|(_, s)| !s.target.is_empty())
        .map(|(i, s)| HistoricalTranslation {
            original_id: s.id,
            source: s.source,
            target: s.target,
            index: i,
        })
        .collect();

    Ok(ExtractedTranslations {
        commit_id,
        file_path,
        translations,
        total_segments,
        translated_segments,
    })
}

/// Parse file content by format (from string, not file)
fn parse_content_by_format(content: &str, format: FileFormat) -> Result<Vec<ParsedSegment>, String> {
    // Write content to a temp file and parse
    let temp_dir = std::env::temp_dir();
    let temp_file = temp_dir.join(format!("housecat_parse_{}.tmp", uuid::Uuid::new_v4()));

    std::fs::write(&temp_file, content).map_err(|e| e.to_string())?;

    let result: Result<Vec<ParsedSegment>, String> = match format {
        FileFormat::Xliff | FileFormat::Xliff2 => {
            XliffParser::new().parse_file(&temp_file)
                .map(|p| p.segments)
                .map_err(|e| e.to_string())
        }
        FileFormat::SdlXliff => {
            SdlXliffParser::new().parse_file(&temp_file)
                .map(|p| p.segments)
                .map_err(|e| e.to_string())
        }
        FileFormat::Json => {
            JsonI18nParser::new().parse_file(&temp_file)
                .map(|p| p.segments)
                .map_err(|e| e.to_string())
        }
        FileFormat::Srt => {
            SrtParser::new().parse_file(&temp_file)
                .map(|p| p.segments)
                .map_err(|e| e.to_string())
        }
        FileFormat::Vtt => {
            VttParser::new().parse_file(&temp_file)
                .map(|p| p.segments)
                .map_err(|e| e.to_string())
        }
        FileFormat::Po => {
            PoParser::new().parse_file(&temp_file)
                .map(|p| p.segments)
                .map_err(|e| e.to_string())
        }
        FileFormat::Yaml => {
            YamlParser::new().parse_file(&temp_file)
                .map(|p| p.segments)
                .map_err(|e| e.to_string())
        }
        _ => Err(format!("Unsupported format for translation extraction: {:?}", format)),
    };

    // Clean up temp file
    let _ = std::fs::remove_file(&temp_file);

    result
}

/// Result of applying historical translations
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplyTranslationsResult {
    /// Number of segments that were updated
    pub updated_count: usize,
    /// Number of translations that matched by source text
    pub matched_count: usize,
    /// Number of translations that couldn't be matched
    pub unmatched_count: usize,
    /// Details of what was updated
    pub updates: Vec<TranslationUpdate>,
}

/// A single translation update
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranslationUpdate {
    pub segment_id: String,
    pub source: String,
    pub old_target: String,
    pub new_target: String,
}

/// Apply historical translations to current segments
#[tauri::command]
pub async fn git_apply_historical_translations(
    state: State<'_, AppState>,
    file_id: String,
    translations: Vec<HistoricalTranslation>,
    overwrite_existing: bool,
) -> Result<ApplyTranslationsResult, String> {
    let file_uuid = Uuid::parse_str(&file_id).map_err(|e| e.to_string())?;

    let segment_repo = SegmentRepository::new(&state.db);
    let current_segments = segment_repo.list_segments_by_file(&file_uuid)
        .map_err(|e| e.to_string())?;

    // Build lookup map: normalized source -> historical translation
    // (duplicate sources collapse to the last occurrence in the file)
    let mut source_to_translation: HashMap<String, &HistoricalTranslation> = HashMap::new();
    for t in &translations {
        let normalized = normalize_source(&t.source);
        source_to_translation.insert(normalized, t);
    }

    let mut updates = Vec::new();
    let mut matched_sources: HashSet<String> = HashSet::new();

    for segment in &current_segments {
        let normalized = normalize_source(&segment.source);

        if let Some(historical) = source_to_translation.get(&normalized) {
            matched_sources.insert(normalized);

            // Skip if segment already has a translation and we're not overwriting
            if !overwrite_existing && !segment.target.is_empty() {
                continue;
            }

            // Skip if the translation is the same
            if segment.target == historical.target {
                continue;
            }

            // Update the segment - keep existing status or set to Translated
            let old_target = segment.target.clone();
            let status = if segment.status == SegmentStatus::Draft {
                SegmentStatus::Translated
            } else {
                segment.status
            };
            segment_repo.update_segment_target(&segment.id, &historical.target, status)
                .map_err(|e| e.to_string())?;

            updates.push(TranslationUpdate {
                segment_id: segment.id.to_string(),
                source: segment.source.clone(),
                old_target,
                new_target: historical.target.clone(),
            });
        }
    }

    // Counts are over unique source texts: duplicates in the historical file
    // collapse into one lookup entry, so they can't make matched > total
    let matched_count = matched_sources.len();
    let unmatched_count = source_to_translation.len().saturating_sub(matched_count);

    Ok(ApplyTranslationsResult {
        updated_count: updates.len(),
        matched_count,
        unmatched_count,
        updates,
    })
}

/// Normalize source text for matching
fn normalize_source(source: &str) -> String {
    source.trim().to_string()
}

/// Revert a single segment's translation to a previous value
/// Used for right-click revert on translation diffs
#[tauri::command]
pub async fn git_revert_segment_translation(
    state: State<'_, AppState>,
    project_id: String,
    file_path: String,
    source: String,
    old_target: String,
    current_target: Option<String>,
) -> Result<bool, String> {
    let project_uuid = Uuid::parse_str(&project_id).map_err(|e| e.to_string())?;

    let project_repo = ProjectRepository::new(&state.db);
    let segment_repo = SegmentRepository::new(&state.db);

    // Get the file by path (git paths use '/', DB paths may use '\' on Windows)
    let files = project_repo.list_files(&project_uuid)
        .map_err(|e| e.to_string())?;

    let normalized_path = file_path.replace('\\', "/");
    let file = files.iter()
        .find(|f| f.relative_path.to_string_lossy().replace('\\', "/") == normalized_path)
        .ok_or_else(|| format!("File not found: {}", file_path))?;

    // Get segments for this file
    let segments = segment_repo.list_segments_by_file(&file.id)
        .map_err(|e| e.to_string())?;

    // Find segments matching the source; if several share it, prefer the one
    // whose current target matches the diff's new value
    let normalized_source = normalize_source(&source);
    let matching: Vec<_> = segments.iter()
        .filter(|s| normalize_source(&s.source) == normalized_source)
        .collect();

    let segment = current_target
        .as_deref()
        .and_then(|t| matching.iter().find(|s| s.target == t).copied())
        .or_else(|| matching.first().copied())
        .ok_or_else(|| format!("Segment not found with source: {}", source))?;

    // Update the segment target to old_target
    segment_repo.update_segment_target(&segment.id, &old_target, segment.status)
        .map_err(|e| e.to_string())?;

    Ok(true)
}
