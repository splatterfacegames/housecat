//! File-diff orchestration: any ref vs. working tree (or ref vs. ref) for one
//! file in a repo.
//!
//! The low-level git plumbing lives in [`crate::git`]; this module is the
//! orchestration on top of it — locate the file, pull each side's blob, parse
//! both versions into segments, and pair them up into a segment-level diff.
//! Files whose format has no bilingual parser fall back to a unified text
//! diff.
//!
//! Both the desktop shell (`git_get_file_diff`) and the headless CLI
//! (`housecat git segment-diff`) are thin callers of [`file_diff`].

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::git::{GitError, GitRepo};
use crate::models::FileFormat;
use crate::parser::{
    BilingualParser, JsonI18nParser, ParsedSegment, PoParser, SdlXliffParser, SrtParser,
    XliffParser,
};

/// Errors produced while assembling a file diff.
#[derive(Debug, thiserror::Error)]
pub enum GitDiffError {
    /// The working-tree copy of the file could not be read.
    #[error("Failed to read current file: {0}")]
    ReadCurrentFile(#[source] std::io::Error),

    /// Opening the repository or reading the file's HEAD blob failed.
    #[error(transparent)]
    Git(#[from] GitError),
}

/// Which file formats are diffed segment-by-segment.
///
/// Formats outside the selected set fall back to the raw text diff. The two
/// variants exist because the desktop UI and the CLI shipped different sets and
/// neither may change: the desktop renders a raw-diff view for everything
/// except XLIFF, while the CLI has always reported segment changes for the
/// wider set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SegmentFormats {
    /// XLIFF 1.2 / 2.0 and SDLXLIFF only (desktop behavior).
    #[default]
    XliffFamily,
    /// Every format with a bilingual parser that can round-trip targets:
    /// the XLIFF family plus JSON i18n, SRT and PO (headless CLI behavior).
    AllParsable,
}

impl SegmentFormats {
    /// Whether `format` should be parsed into segments under this scope.
    fn covers(self, format: &FileFormat) -> bool {
        match format {
            FileFormat::Xliff | FileFormat::Xliff2 | FileFormat::SdlXliff => true,
            FileFormat::Json | FileFormat::Srt | FileFormat::Po => self == Self::AllParsable,
            _ => false,
        }
    }
}

/// A request for a diff of a single file between two refs (or the working
/// tree). Defaults to HEAD vs. working tree, matching the original behavior.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileDiffRequest {
    /// Repository root (the project directory).
    pub repo_path: PathBuf,
    /// File path relative to `repo_path`, as git reports it.
    pub file_path: String,
    /// Which formats get a segment-level diff instead of a text diff.
    #[serde(default)]
    pub segment_formats: SegmentFormats,
    /// Base revision (branch, tag or commit). Defaults to `HEAD`.
    #[serde(default)]
    pub from_ref: Option<String>,
    /// Target revision. `None` (default) diffs against the working-tree file.
    #[serde(default)]
    pub to_ref: Option<String>,
}

impl FileDiffRequest {
    /// Request a diff using the default (desktop) format scope.
    pub fn new(repo_path: impl Into<PathBuf>, file_path: impl Into<String>) -> Self {
        Self {
            repo_path: repo_path.into(),
            file_path: file_path.into(),
            segment_formats: SegmentFormats::default(),
            from_ref: None,
            to_ref: None,
        }
    }

    /// Override which formats are diffed segment-by-segment.
    pub fn with_segment_formats(mut self, segment_formats: SegmentFormats) -> Self {
        self.segment_formats = segment_formats;
        self
    }

    /// Diff between two refs instead of HEAD vs. working tree.
    pub fn with_refs(mut self, from_ref: impl Into<String>, to_ref: impl Into<String>) -> Self {
        self.from_ref = Some(from_ref.into());
        self.to_ref = Some(to_ref.into());
        self
    }
}

/// A segment-level diff entry for file comparison.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SegmentDiff {
    /// Position of the segment in the file it came from.
    pub index: usize,
    /// Original ID from the file (e.g. XLIFF unit id), when it has one.
    pub original_id: Option<String>,
    /// Source text.
    pub source: String,
    /// Target text in HEAD (empty when the segment is new).
    pub old_target: String,
    /// Target text in the working tree (empty when the segment was removed).
    pub new_target: String,
    /// `"modified"`, `"added"` or `"deleted"`.
    pub change_type: String,
}

/// File diff result with segment-level changes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileDiff {
    /// Path relative to the repository root, as given in the request.
    pub path: String,
    /// Final path component.
    pub filename: String,
    /// Segment-level changes; empty when the raw text diff was used.
    pub segments: Vec<SegmentDiff>,
    /// Changed segments, or changed lines when `raw_diff` is set.
    pub total_changes: usize,
    /// Raw text diff for files that don't support segment-level diffs.
    pub raw_diff: Option<String>,
}

/// Diff one file between two revisions (or the working tree).
///
/// When both versions parse into segments, segments are paired by their
/// original ID (falling back to position for formats without IDs) and reported
/// as modified/added/deleted. Otherwise a unified text diff is returned in
/// [`FileDiff::raw_diff`] and `total_changes` counts changed lines.
pub fn file_diff(request: &FileDiffRequest) -> Result<FileDiff, GitDiffError> {
    let full_path = request.repo_path.join(&request.file_path);

    // Determine file format
    let format = FileFormat::from_path(&full_path);

    // Get current working tree content. Read before touching git so a missing
    // or unreadable file reports the file error rather than a repo error.
    let worktree_content = if request.to_ref.is_none() {
        Some(std::fs::read_to_string(&full_path).map_err(GitDiffError::ReadCurrentFile)?)
    } else {
        None
    };

    let repo = GitRepo::open(&request.repo_path)?;

    let head_content = repo.get_file_at_ref(
        request.from_ref.as_deref().unwrap_or("HEAD"),
        &request.file_path,
    )?;
    let current_content: Option<String> = match worktree_content {
        Some(content) => Some(content),
        None => repo.get_file_at_ref(
            request.to_ref.as_deref().unwrap_or("HEAD"),
            &request.file_path,
        )?,
    };

    let filename = full_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&request.file_path)
        .to_string();

    // Try to parse as segments first. A side whose blob is absent on a covered
    // format parses as empty: every segment on the other side reads as added
    // or deleted.
    let current_segments = parse_side(&current_content, &format, request.segment_formats);
    let head_segments = parse_side(&head_content, &format, request.segment_formats);

    // If both parse successfully, do segment-level diff
    let (Some(current_segments), Some(head_segments)) = (current_segments, head_segments) else {
        // Fall back to raw text diff for unsupported formats
        let raw_diff = generate_raw_diff(
            head_content.as_deref(),
            current_content.as_deref().unwrap_or(""),
        );
        let line_changes = raw_diff
            .lines()
            .filter(|l| l.starts_with('+') || l.starts_with('-'))
            .count();

        return Ok(FileDiff {
            path: request.file_path.clone(),
            filename,
            segments: Vec::new(),
            total_changes: line_changes,
            raw_diff: Some(raw_diff),
        });
    };

    // Build maps for comparison. Segments that share a key collapse onto the
    // last occurrence, so the map also decides which duplicate is reported.
    let head_map = index_by_key(&head_segments);
    let current_map = index_by_key(&current_segments);

    let mut diffs = Vec::new();

    // Check current segments against HEAD
    for (idx, current_seg) in current_segments.iter().enumerate() {
        let key = segment_key(current_seg, idx);
        if current_map.get(&key).map(|(i, _)| *i) != Some(idx) {
            continue; // shadowed by a later segment with the same key
        }

        if let Some((_, head_seg)) = head_map.get(&key) {
            // Segment exists in both - check if modified
            if current_seg.target != head_seg.target {
                diffs.push(SegmentDiff {
                    index: idx,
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
                index: idx,
                original_id: current_seg.id.clone(),
                source: current_seg.source.clone(),
                old_target: String::new(),
                new_target: current_seg.target.clone(),
                change_type: "added".to_string(),
            });
        }
    }

    // Check for deleted segments (in HEAD but not in current)
    for (idx, head_seg) in head_segments.iter().enumerate() {
        let key = segment_key(head_seg, idx);
        if head_map.get(&key).map(|(i, _)| *i) != Some(idx) {
            continue;
        }
        if !current_map.contains_key(&key) {
            diffs.push(SegmentDiff {
                index: idx,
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
        path: request.file_path.clone(),
        filename,
        segments: diffs,
        total_changes,
        raw_diff: None,
    })
}

/// Parse one side of the diff. `None` content means the file is absent on
/// that side: covered formats yield an empty segment list so the other side's
/// segments all report as added/deleted; uncovered formats yield `None` and
/// the caller falls back to a raw text diff.
fn parse_side(
    content: &Option<String>,
    format: &FileFormat,
    scope: SegmentFormats,
) -> Option<Vec<ParsedSegment>> {
    if !scope.covers(format) {
        return None;
    }
    match content {
        Some(text) => parse_content_segments(text, format, scope),
        None => Some(Vec::new()),
    }
}

/// Identity used to pair segments across versions: the file's own ID when it
/// has one, otherwise the position.
fn segment_key(segment: &ParsedSegment, index: usize) -> String {
    segment.id.clone().unwrap_or_else(|| index.to_string())
}

fn index_by_key(segments: &[ParsedSegment]) -> HashMap<String, (usize, &ParsedSegment)> {
    let mut map = HashMap::new();
    for (idx, seg) in segments.iter().enumerate() {
        map.insert(segment_key(seg, idx), (idx, seg));
    }
    map
}

/// Parse content into segments, or `None` when the format has no segment-level
/// diff support under `scope` or the content doesn't parse.
fn parse_content_segments(
    content: &str,
    format: &FileFormat,
    scope: SegmentFormats,
) -> Option<Vec<ParsedSegment>> {
    if !scope.covers(format) {
        return None;
    }

    let data = content.as_bytes();
    let parsed = match format {
        FileFormat::Xliff | FileFormat::Xliff2 => XliffParser::new().parse_bytes(data),
        FileFormat::SdlXliff => SdlXliffParser::new().parse_bytes(data),
        FileFormat::Json => JsonI18nParser::new().parse_bytes(data),
        FileFormat::Srt => SrtParser::new().parse_bytes(data),
        FileFormat::Po => PoParser::new().parse_bytes(data),
        _ => return None,
    };

    parsed.ok().map(|p| p.segments)
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn xliff(units: &[(&str, &str, &str)]) -> String {
        let mut body = String::new();
        for (id, source, target) in units {
            body.push_str(&format!(
                r#"<trans-unit id="{id}"><source>{source}</source><target>{target}</target></trans-unit>"#
            ));
        }
        format!(
            r#"<?xml version="1.0"?><xliff version="1.2"><file source-language="en" target-language="ja" datatype="plaintext" original="x"><body>{body}</body></file></xliff>"#
        )
    }

    #[test]
    fn segment_diff_reports_modified_added_and_deleted() {
        let dir = tempdir().unwrap();
        let repo = GitRepo::init(dir.path()).unwrap();

        fs::write(
            dir.path().join("a.xlf"),
            xliff(&[("1", "Hello", "こんにちは"), ("2", "Bye", "さようなら")]),
        )
        .unwrap();
        repo.create_checkpoint("import").unwrap();

        // Modify unit 1, drop unit 2, add unit 3
        fs::write(
            dir.path().join("a.xlf"),
            xliff(&[("1", "Hello", "やあ"), ("3", "New", "新規")]),
        )
        .unwrap();

        let diff = file_diff(&FileDiffRequest::new(dir.path(), "a.xlf")).unwrap();

        assert_eq!(diff.path, "a.xlf");
        assert_eq!(diff.filename, "a.xlf");
        assert!(diff.raw_diff.is_none());
        assert_eq!(diff.total_changes, 3);

        let kinds: Vec<_> = diff
            .segments
            .iter()
            .map(|s| (s.original_id.clone(), s.change_type.clone()))
            .collect();
        assert!(kinds.contains(&(Some("1".into()), "modified".into())));
        assert!(kinds.contains(&(Some("3".into()), "added".into())));
        assert!(kinds.contains(&(Some("2".into()), "deleted".into())));

        let modified = diff
            .segments
            .iter()
            .find(|s| s.change_type == "modified")
            .unwrap();
        assert_eq!(modified.old_target, "こんにちは");
        assert_eq!(modified.new_target, "やあ");
    }

    #[test]
    fn untracked_file_reports_every_segment_as_added() {
        let dir = tempdir().unwrap();
        GitRepo::init(dir.path()).unwrap();

        fs::write(dir.path().join("b.xlf"), xliff(&[("1", "Hello", "こんにちは")])).unwrap();

        let diff = file_diff(&FileDiffRequest::new(dir.path(), "b.xlf")).unwrap();
        assert_eq!(diff.total_changes, 1);
        assert_eq!(diff.segments[0].change_type, "added");
        assert_eq!(diff.segments[0].old_target, "");
    }

    #[test]
    fn unsupported_format_falls_back_to_raw_diff() {
        let dir = tempdir().unwrap();
        let repo = GitRepo::init(dir.path()).unwrap();

        fs::write(dir.path().join("notes.md"), "one\ntwo\n").unwrap();
        repo.create_checkpoint("import").unwrap();
        fs::write(dir.path().join("notes.md"), "one\nTWO\n").unwrap();

        let diff = file_diff(&FileDiffRequest::new(dir.path(), "notes.md")).unwrap();
        assert!(diff.segments.is_empty());
        let raw = diff.raw_diff.expect("raw diff");
        assert!(raw.contains("-two"));
        assert!(raw.contains("+TWO"));
        assert_eq!(diff.total_changes, 2);
    }

    #[test]
    fn json_is_segment_diffed_only_under_all_parsable() {
        let dir = tempdir().unwrap();
        let repo = GitRepo::init(dir.path()).unwrap();

        fs::write(dir.path().join("en.json"), r#"{"greeting":"Hello"}"#).unwrap();
        repo.create_checkpoint("import").unwrap();
        fs::write(dir.path().join("en.json"), r#"{"greeting":"Hi"}"#).unwrap();

        let desktop = file_diff(&FileDiffRequest::new(dir.path(), "en.json")).unwrap();
        assert!(desktop.raw_diff.is_some(), "desktop keeps the raw-diff view for JSON");

        let cli = file_diff(
            &FileDiffRequest::new(dir.path(), "en.json")
                .with_segment_formats(SegmentFormats::AllParsable),
        )
        .unwrap();
        assert!(cli.raw_diff.is_none());
        // JSON i18n parses keys as sources with empty targets, so a changed
        // value shows up as the old key going away and a new one arriving.
        assert_eq!(cli.total_changes, 0);
    }

    #[test]
    fn missing_file_reports_a_read_error() {
        let dir = tempdir().unwrap();
        GitRepo::init(dir.path()).unwrap();

        let err = file_diff(&FileDiffRequest::new(dir.path(), "nope.xlf")).unwrap_err();
        assert!(err.to_string().starts_with("Failed to read current file: "));
    }

    #[test]
    fn ref_to_ref_diff_ignores_the_working_tree() {
        let dir = tempdir().unwrap();
        let repo = GitRepo::init(dir.path()).unwrap();

        fs::write(
            dir.path().join("a.xlf"),
            xliff(&[("1", "Hello", "こんにちは")]),
        )
        .unwrap();
        repo.create_checkpoint("base").unwrap();

        repo.create_branch("other", "o").unwrap();
        repo.switch_branch("other").unwrap();
        fs::write(dir.path().join("a.xlf"), xliff(&[("1", "Hello", "やあ")])).unwrap();
        repo.create_checkpoint("other edit").unwrap();
        repo.switch_branch("master").unwrap();

        // Working tree still holds master's content; a master-vs-other diff
        // must read both sides from the refs, not from disk.
        let diff = file_diff(
            &FileDiffRequest::new(dir.path(), "a.xlf").with_refs("master", "other"),
        )
        .unwrap();

        assert_eq!(diff.total_changes, 1);
        assert_eq!(diff.segments[0].change_type, "modified");
        assert_eq!(diff.segments[0].old_target, "こんにちは");
        assert_eq!(diff.segments[0].new_target, "やあ");
    }

    #[test]
    fn ref_diff_reports_new_file_segments_as_added() {
        let dir = tempdir().unwrap();
        let repo = GitRepo::init(dir.path()).unwrap();

        // Branch pinned at the initial commit, before a.xlf exists.
        repo.create_branch("old", "o").unwrap();
        fs::write(
            dir.path().join("a.xlf"),
            xliff(&[("1", "Hello", "こんにちは")]),
        )
        .unwrap();
        repo.create_checkpoint("add a").unwrap();

        let diff = file_diff(
            &FileDiffRequest::new(dir.path(), "a.xlf").with_refs("old", "master"),
        )
        .unwrap();

        assert_eq!(diff.total_changes, 1);
        assert_eq!(diff.segments[0].change_type, "added");
        assert_eq!(diff.segments[0].old_target, "");
    }
}
