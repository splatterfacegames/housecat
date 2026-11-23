//! Git/version control commands

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::State;
use uuid::Uuid;

use crate::db::{ProjectRepository, SegmentRepository};
use crate::git::{CommitGraph, CommitInfo, ExtensionAnalysis, GitRepo, MergeResult, UntrackedFile, VersionDiff, VisualBranchInfo};
use crate::models::FileFormat;
use crate::parser::ParsedSegment;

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
    /// Whether the database target is present; `new_target` alone cannot
    /// tell a deliberately blank line from an untranslated one.
    pub new_target_present: bool,
    pub staged: bool,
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

#[tauri::command]
pub async fn git_create_checkpoint(path: String, message: String) -> Result<String, String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.create_checkpoint(&message).map_err(|e| e.to_string())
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
pub async fn git_list_branches(path: String) -> Result<Vec<VisualBranchInfo>, String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.list_visual_branches().map_err(|e| e.to_string())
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
pub async fn git_rename_branch(path: String, old_name: String, new_name: String) -> Result<(), String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.rename_branch(&old_name, &new_name).map_err(|e| e.to_string())
}

/// Repo-relative paths of files with unresolved merge conflicts.
/// Empty when no merge is in progress.
#[tauri::command]
pub async fn git_merge_conflicts(path: String) -> Result<Vec<String>, String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.merge_conflicts().map_err(|e| e.to_string())
}

/// Abort an in-progress merge, restoring the working tree to HEAD.
#[tauri::command]
pub async fn git_abort_merge(path: String) -> Result<(), String> {
    let repo = GitRepo::open(&PathBuf::from(&path)).map_err(|e| e.to_string())?;
    repo.abort_merge().map_err(|e| e.to_string())
}

/// Segment-level diff of a single file between two revisions (or the working
/// tree when `to_ref` is omitted). Falls back to a unified text diff for
/// formats without a bilingual parser.
#[tauri::command]
pub async fn git_get_file_diff(
    path: String,
    file_path: String,
    from_ref: Option<String>,
    to_ref: Option<String>,
) -> Result<crate::services::git_diff::FileDiff, String> {
    let mut request = crate::services::git_diff::FileDiffRequest::new(
        PathBuf::from(&path),
        file_path,
    )
    .with_segment_formats(crate::services::git_diff::SegmentFormats::AllParsable);
    request.from_ref = from_ref;
    request.to_ref = to_ref;
    crate::services::git_diff::file_diff(&request).map_err(|e| e.to_string())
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
    uncommitted_changes_inner(&state.db, &project_id)
}

/// The body of `git_get_uncommitted_changes`, testable without a Tauri `State`.
pub(crate) fn uncommitted_changes_inner(
    db: &housecat_core::Database,
    project_id: &str,
) -> Result<ChangeSummary, String> {
    let project_uuid = Uuid::parse_str(project_id).map_err(|e| e.to_string())?;

    let project_repo = ProjectRepository::new(db);
    let segment_repo = SegmentRepository::new(db);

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
            file_targets.insert(key, written_text(seg.export_text()));
        }

        // Compare each DB segment with file segment
        for db_seg in db_segments {
            let key = db_seg.metadata.original_id.clone()
                .unwrap_or_else(|| db_seg.index.to_string());

            let file_target = file_targets.get(&key).cloned().unwrap_or_default();

            // Check if what we would write differs from what is on disk.
            // The writer chooses on presence, so the comparison does too.
            let would_write = written_text(if db_seg.target_present {
                &db_seg.target
            } else {
                &db_seg.source
            });
            if would_write != file_target {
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
                    new_target_present: db_seg.target_present,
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
        if let std::collections::hash_map::Entry::Vacant(e) = file_cache.entry(seg.file_id) {
            let file_path = project_path.join(&file.relative_path);
            if file_path.exists() {
                let file_segments = parse_file_segments(&file_path, &file.format)?;
                let mut targets = HashMap::new();
                for (idx, fs) in file_segments.iter().enumerate() {
                    let key = fs.id.clone().unwrap_or_else(|| idx.to_string());
                    targets.insert(key, written_text(fs.export_text()));
                }
                e.insert(targets);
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
            new_target_present: seg.target_present,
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
    commit_translation_changes_inner(&state.db, &project_id, &message)
}

/// The body of `git_commit_translation_changes`, testable without a Tauri
/// `State`. Every staged segment reaches the writer as its exact presence
/// pair; the writer for the file's format decides what an absent or a
/// present-empty target becomes on disk.
pub(crate) fn commit_translation_changes_inner(
    db: &housecat_core::Database,
    project_id: &str,
    message: &str,
) -> Result<String, String> {
    let project_uuid = Uuid::parse_str(project_id).map_err(|e| e.to_string())?;

    let project_repo = ProjectRepository::new(db);
    let segment_repo = SegmentRepository::new(db);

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

        let file_path = resolve_project_file(&project_path, &file.relative_path)?;

        // Export updated segments to file
        export_segments_to_file(&file_path, &file.format, segments)?;
    }

    // Create git commit
    let repo = GitRepo::open(&project_path).map_err(|e| e.to_string())?;

    // Stage all modified files
    for file_id in segments_by_file.keys() {
        if let Some(file) = file_map.get(file_id) {
            let abs_path = resolve_project_file(&project_path, &file.relative_path)?;
            repo.stage_file(&abs_path).map_err(|e| e.to_string())?;
        }
    }

    // Create commit
    let commit_id = repo.create_checkpoint(message).map_err(|e| e.to_string())?;

    // Clear staged flags
    segment_repo.clear_staged(&project_uuid).map_err(|e| e.to_string())?;

    Ok(commit_id)
}

// =========================================================
// Helper Functions
// =========================================================

/// The text a writer puts on disk for a segment, decoded for comparison.
///
/// The writer chooses between the target and the source fallback on
/// *presence* (`ParsedSegment::export_text`): a present target — including a
/// present-empty one, written as `""` — is the target; an absent one falls
/// back to the source. Monolingual formats (Lua tables, JSON, YAML, ...)
/// parse back with an absent target and the written value as the source, so
/// the same rule on the parsed side yields the written value again.
///
/// Escape sequences are decoded so both sides of a comparison sit on the same
/// side of the writer's escaping: a target holding the two characters `\n`
/// round-trips through the file as a real newline, and the two must compare
/// equal or the segment stays dirty no matter how often it is committed.
fn written_text(text: &str) -> String {
    crate::parser::lua_table::LuaTableParser::unescape(text)
}

/// Collapse `.` and `..` components without touching the filesystem
fn normalize(path: &std::path::Path) -> PathBuf {
    use std::path::Component;

    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

/// Resolve a stored file path inside the project directory.
///
/// Older projects stored the absolute path of the imported asset. Writing to
/// those would modify files the translator never asked us to touch, so they are
/// rejected and must be re-imported.
fn resolve_project_file(
    project_path: &std::path::Path,
    relative_path: &std::path::Path,
) -> Result<PathBuf, String> {
    let resolved = project_path.join(relative_path);
    let canonical_project = project_path
        .canonicalize()
        .unwrap_or_else(|_| normalize(project_path));
    let canonical_resolved = resolved
        .canonicalize()
        .unwrap_or_else(|_| normalize(&resolved));

    if canonical_resolved.starts_with(&canonical_project) {
        Ok(resolved)
    } else {
        Err(format!(
            "{} lives outside the project directory; re-import it so checkpoints stay inside the project",
            relative_path.display()
        ))
    }
}

/// Parse file segments based on format
fn parse_file_segments(path: &Path, format: &FileFormat) -> Result<Vec<ParsedSegment>, String> {
    let parsed = super::file::parse_file_by_format(path, *format)?;
    Ok(parsed.segments)
}

/// Export segments to file (update targets in place)
fn export_segments_to_file(
    path: &Path,
    format: &FileFormat,
    segments: &[crate::models::Segment],
) -> Result<(), String> {

    // Read current file
    let content = std::fs::read_to_string(path)
        .map_err(|e| format!("Failed to read file: {e}"))?;

    // Build a map of segment updates by original_id, carrying the exact
    // presence pair: the writer, not this function, decides what an absent
    // or a present-empty target becomes on disk.
    let mut updates: HashMap<String, (&str, bool)> = HashMap::new();
    for seg in segments {
        let key = seg.metadata.original_id.clone()
            .unwrap_or_else(|| seg.index.to_string());
        updates.insert(key, (seg.target.as_str(), seg.target_present));
    }

    // For XLIFF, we need to update target elements
    // This is a simplified in-place update using regex
    let updated_content = match format {
        FileFormat::Xliff | FileFormat::Xliff2 | FileFormat::SdlXliff => {
            update_xliff_targets(&content, &updates)?
        }
        // Every other format round-trips through its own parser/writer pair
        _ => return rewrite_via_parser(path, format, &content, &updates),
    };

    // Write back
    std::fs::write(path, updated_content)
        .map_err(|e| format!("Failed to write file: {e}"))?;

    Ok(())
}

/// Rewrite a non-XLIFF file by re-parsing it, applying the new targets and
/// serializing it with the writer for its format.
fn rewrite_via_parser(
    path: &Path,
    format: &FileFormat,
    content: &str,
    updates: &HashMap<String, (&str, bool)>,
) -> Result<(), String> {
    let mut parsed = super::file::parse_file_by_format(path, *format)?;

    for (idx, segment) in parsed.segments.iter_mut().enumerate() {
        let key = segment.id.clone().unwrap_or_else(|| idx.to_string());
        if let Some((target, present)) = updates.get(&key) {
            segment.target = (*target).to_string();
            segment.target_present = *present;
        }
    }

    if *format == FileFormat::Lua {
        parsed.metadata.properties.insert(
            crate::parser::lua_table::TEMPLATE_KEY.to_string(),
            content.to_string(),
        );
    }

    super::file::write_parsed_file(path, format.as_str(), &parsed)
}

/// Update target elements in XLIFF content
fn update_xliff_targets(content: &str, updates: &HashMap<String, (&str, bool)>) -> Result<String, String> {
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
                        // XLIFF has no source fallback: the target element
                        // holds the target text whether present or absent
                        // (an absent target's text is empty by invariant).
                        if let Some((new_target, _present)) = updates.get(id) {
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
            Err(e) => return Err(format!("XML error: {e:?}")),
        }
        buf.clear();
    }

    let result = writer.into_inner().into_inner();
    String::from_utf8(result).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the checkpoint would write for a database pair, before decoding.
    fn db_side(target: &str, present: bool, source: &str) -> String {
        written_text(if present { target } else { source })
    }

    /// What the parsed file yields for the same line: the parser lifts by
    /// emptiness, so the written value comes back as the source of an absent
    /// segment (`export_text` = source).
    fn file_side(parsed_target: &str, parsed_source: &str) -> String {
        let segment = crate::parser::ParsedSegment {
            id: None,
            source: parsed_source.into(),
            target: parsed_target.into(),
            target_present: !parsed_target.is_empty(),
            state: None,
            notes: vec![],
            context: None,
            max_length: None,
            speaker: None,
            properties: Default::default(),
        };
        written_text(segment.export_text())
    }

    #[test]
    fn escaped_targets_match_their_written_form() {
        // A target holding the two characters `\n` is written as an escape and
        // parses back as a real newline; both must compare equal.
        assert_eq!(
            db_side(r"一行目\n二行目", true, "first"),
            file_side("", "一行目\n二行目")
        );
    }

    #[test]
    fn monolingual_files_compare_against_the_written_text() {
        // A Lua table parses back with an absent target, so the translated
        // value arrives as the source; comparing raw targets would keep
        // reporting a committed segment as changed.
        assert_eq!(
            file_side("", "それはできない。"),
            db_side("それはできない。", true, "I can't do that.")
        );
        assert_ne!(
            file_side("", "I can't do that."),
            db_side("それはできない。", true, "I can't do that.")
        );
    }

    #[test]
    fn present_empty_and_absent_compare_distinctly_against_the_written_file() {
        // A present-empty target is written as "" and parses back as source
        // ""; an absent target is written as its source. The two never compare
        // equal to each other's file form, and each is stable against its own.
        assert_eq!(db_side("", true, "Hello"), file_side("", ""));
        assert_eq!(db_side("", false, "Hello"), file_side("", "Hello"));
        assert_ne!(db_side("", true, "Hello"), file_side("", "Hello"));
        assert_ne!(db_side("", false, "Hello"), file_side("", ""));
    }

    /// Packet L00-02, item 1: a checkpoint carries the pair. A present-empty
    /// and an absent segment of one JSON file commit as `""` and as the
    /// source respectively, the comparison is stable afterwards (neither
    /// stays dirty), and the change list states each row's presence.
    #[test]
    fn checkpoint_records_present_empty_and_absent_distinctly_and_stays_clean() {
        use crate::db::{ProjectRepository, SegmentRepository};
        use crate::models::{FileStats, LanguageCode, Project, ProjectFile, TargetState};

        let dir = tempfile::tempdir().unwrap();
        GitRepo::init(dir.path()).unwrap();
        let file_path = dir.path().join("strings.json");
        std::fs::write(&file_path, "{
  \"blank\": \"Hello\",
  \"untouched\": \"World\"
}
").unwrap();
        let parsed = super::super::file::parse_file_by_format(&file_path, FileFormat::Json).unwrap();
        assert_eq!(parsed.segments.len(), 2);

        let db = crate::db::Database::in_memory().unwrap();
        let project = Project::new(
            "checkpoint".into(),
            LanguageCode::new_unchecked("en"),
            LanguageCode::new_unchecked("ja"),
            dir.path().to_path_buf(),
        );
        let projects = ProjectRepository::new(&db);
        projects.create_project(&project).unwrap();
        let file = ProjectFile {
            id: Uuid::new_v4(),
            project_id: project.id,
            filename: "strings.json".into(),
            format: FileFormat::Json,
            relative_path: "strings.json".into(),
            imported_at: chrono::Utc::now(),
            modified_at: chrono::Utc::now(),
            stats: FileStats::default(),
            metadata: parsed.metadata.properties.clone(),
        };
        projects.add_file(&file).unwrap();
        let mut rows: Vec<crate::models::Segment> = parsed
            .segments
            .iter()
            .enumerate()
            .map(|(i, s)| housecat_core::parser::parsed_segment_to_model(file.id, project.id, i as u32, s))
            .collect();
        // Presence is stated: "blank" is present-empty, "untouched" is absent.
        rows[0].set_target_state(TargetState::present(String::new()));
        rows[1].set_target_state(TargetState::absent());
        let segments = SegmentRepository::new(&db);
        segments.bulk_insert_segments(&rows).unwrap();

        // Before the checkpoint the present-empty row is a change (the file
        // still holds the source); the absent row is not.
        let summary = uncommitted_changes_inner(&db, &project.id.to_string()).unwrap();
        assert_eq!(summary.segments_changed, 1);
        assert_eq!(summary.changes[0].original_id.as_deref(), Some("/blank"));
        assert_eq!(summary.changes[0].new_target, "");
        assert!(summary.changes[0].new_target_present);

        segments.stage_segments(&[rows[0].id, rows[1].id]).unwrap();
        let commit = commit_translation_changes_inner(&db, &project.id.to_string(), "presence").unwrap();
        assert!(!commit.is_empty());

        // The file records the two distinctly: "" for present-empty, the
        // source for absent. Nothing derives presence from the text.
        let written: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file_path).unwrap()).unwrap();
        assert_eq!(written["blank"], "");
        assert_eq!(written["untouched"], "World");

        // After the checkpoint neither row is dirty: the comparison uses the
        // same presence rule as the writer.
        let summary = uncommitted_changes_inner(&db, &project.id.to_string()).unwrap();
        assert_eq!(summary.segments_changed, 0, "{:?}", summary.changes);
        // Staged flags are cleared by the commit.
        assert!(segments.get_staged_segments(&project.id).unwrap().is_empty());
    }

    #[test]
    fn resolves_paths_inside_the_project() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("text.lua");
        std::fs::write(&file, "local t = {}\nreturn t\n").unwrap();

        let resolved =
            resolve_project_file(dir.path(), std::path::Path::new("text.lua")).unwrap();
        assert_eq!(std::fs::canonicalize(resolved).unwrap(), std::fs::canonicalize(file).unwrap());
    }

    #[test]
    fn rejects_paths_outside_the_project() {
        let project = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let asset = outside.path().join("original.lua");
        std::fs::write(&asset, "local t = {}\nreturn t\n").unwrap();

        assert!(resolve_project_file(project.path(), &asset).is_err());
        assert!(resolve_project_file(project.path(), std::path::Path::new("../escape.lua")).is_err());
    }
}
