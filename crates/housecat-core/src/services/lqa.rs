//! Local review workflow & structured LQA/MQM scoring (journey H-28).
//!
//! Stores structured MQM/LQA issues inside `segments.metadata.properties`
//! under [`META_LQA_ISSUES_KEY`] (JSON array) and uses native `SegmentStatus`
//! (`reviewed` / `approved` / `rejected` / `translated`) + `SegmentNote` for
//! review state & comments — zero DDL/schema changes and 100% preserved across
//! format-3 project archive backup/restore.
//!
//! **Open product-workflow defaults (overridable per report call):**
//! - MQM severity weights: `minor = 1`, `major = 5`, `critical = 25`
//! - MQM score formula: `max(0.0, 100.0 - (weighted_penalty / max(word_count, 1) * 1000.0))`
//! - Default pass threshold: `95.0`

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use crate::db::{Database, DbError, ProjectRepository, SegmentRepository};
use crate::models::{NoteType, Segment, SegmentNote, SegmentStatus};
use crate::services::byron_kit;

pub const META_LQA_ISSUES_KEY: &str = "housecat:lqa_issues";
pub const DEFAULT_PASS_THRESHOLD: f64 = 95.0;

#[derive(Debug, Error)]
pub enum LqaError {
    #[error("database error: {0}")]
    Database(#[from] DbError),
    #[error("project {0} not found")]
    ProjectNotFound(Uuid),
    #[error("file {0} not found")]
    FileNotFound(Uuid),
    #[error("segment {0} not found")]
    SegmentNotFound(Uuid),
    #[error("LQA issue {0} not found on segment {1}")]
    IssueNotFound(Uuid, Uuid),
    #[error("invalid {field}: `{value}`")]
    InvalidEnum { field: &'static str, value: String },
    #[error("{0}")]
    ByronGuard(String),
    #[error("refusing to write through symlink at {0}")]
    SymlinkDestination(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, LqaError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LqaCategory {
    Accuracy,
    Fluency,
    Terminology,
    Style,
    Locale,
    Voice,
    Other,
}

impl LqaCategory {
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "accuracy" => Ok(Self::Accuracy),
            "fluency" => Ok(Self::Fluency),
            "terminology" => Ok(Self::Terminology),
            "style" => Ok(Self::Style),
            "locale" => Ok(Self::Locale),
            "voice" => Ok(Self::Voice),
            "other" => Ok(Self::Other),
            other => Err(LqaError::InvalidEnum {
                field: "category",
                value: other.to_string(),
            }),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Accuracy => "accuracy",
            Self::Fluency => "fluency",
            Self::Terminology => "terminology",
            Self::Style => "style",
            Self::Locale => "locale",
            Self::Voice => "voice",
            Self::Other => "other",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LqaSeverity {
    Minor,
    Major,
    Critical,
}

impl LqaSeverity {
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "minor" => Ok(Self::Minor),
            "major" => Ok(Self::Major),
            "critical" => Ok(Self::Critical),
            other => Err(LqaError::InvalidEnum {
                field: "severity",
                value: other.to_string(),
            }),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Minor => "minor",
            Self::Major => "major",
            Self::Critical => "critical",
        }
    }

    /// Standard MQM penalty points (minor=1, major=5, critical=25).
    pub fn penalty_points(&self) -> u32 {
        match self {
            Self::Minor => 1,
            Self::Major => 5,
            Self::Critical => 25,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LqaIssue {
    pub id: Uuid,
    pub category: LqaCategory,
    pub severity: LqaSeverity,
    pub penalty_points: u32,
    pub comment: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub resolved: bool,
    pub created_at: DateTime<Utc>,
    #[serde(default)]
    pub resolved_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewSetReport {
    pub segment_id: Uuid,
    pub previous_status: SegmentStatus,
    pub status: SegmentStatus,
    pub comment_added: bool,
    pub changed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LqaIssueAddReport {
    pub segment_id: Uuid,
    pub issue: LqaIssue,
    pub changed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LqaIssueResolveReport {
    pub segment_id: Uuid,
    pub issue_id: Uuid,
    pub resolved: bool,
    pub changed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LqaReportRow {
    pub segment_id: Uuid,
    pub file_id: Uuid,
    pub segment_number: u32,
    pub source: String,
    pub target: String,
    pub issue: LqaIssue,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LqaScoreReport {
    pub project_id: Uuid,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_id: Option<Uuid>,
    pub segments_evaluated: usize,
    pub total_source_words: usize,
    pub open_issues: usize,
    pub resolved_issues: usize,
    pub weighted_penalty_points: u32,
    pub mqm_score: f64,
    pub pass_threshold: f64,
    pub passed: bool,
    pub by_category: BTreeMap<String, usize>,
    pub by_severity: BTreeMap<String, usize>,
    pub by_review_status: BTreeMap<String, usize>,
    pub issues: Vec<LqaReportRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LqaExportReport {
    pub output_path: String,
    pub format: String,
    pub open_issues: usize,
    pub mqm_score: f64,
    pub passed: bool,
    pub changed: bool,
}

pub fn parse_segment_issues(seg: &Segment) -> Vec<LqaIssue> {
    seg.metadata
        .properties
        .get(META_LQA_ISSUES_KEY)
        .and_then(|raw| serde_json::from_str::<Vec<LqaIssue>>(raw).ok())
        .unwrap_or_default()
}

fn write_segment_metadata(db: &Database, seg: &Segment) -> Result<()> {
    let conn = db.get()?;
    let metadata_json = serde_json::to_string(&seg.metadata)?;
    conn.execute(
        "UPDATE segments SET metadata = ?2, modified_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = ?1",
        rusqlite::params![seg.id.to_string(), metadata_json],
    )
    .map_err(DbError::from)?;
    Ok(())
}

/// Parse an allowed review target status (`reviewed`, `approved`, `rejected`, `translated`).
pub fn parse_review_status(raw: &str) -> Result<SegmentStatus> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "reviewed" => Ok(SegmentStatus::Reviewed),
        "approved" => Ok(SegmentStatus::Approved),
        "rejected" => Ok(SegmentStatus::Rejected),
        "translated" => Ok(SegmentStatus::Translated),
        other => Err(LqaError::InvalidEnum {
            field: "status",
            value: other.to_string(),
        }),
    }
}

/// Set a segment's review state (`reviewed` / `approved` / `rejected` / `translated`)
/// and optionally attach a review comment note.
pub fn set_segment_review(
    db: &Database,
    segment_id: Uuid,
    status: SegmentStatus,
    comment: Option<&str>,
    author: Option<&str>,
    dry_run: bool,
) -> Result<ReviewSetReport> {
    let repo = SegmentRepository::new(db);
    let seg = repo
        .get_segment(&segment_id)?
        .ok_or(LqaError::SegmentNotFound(segment_id))?;

    let clean_comment = comment.map(str::trim).filter(|c| !c.is_empty());
    let duplicate_comment = clean_comment.is_some_and(|text| {
        seg.notes
            .iter()
            .any(|n| n.content.trim() == text && n.author.as_deref() == author)
    });
    let will_add_comment = clean_comment.is_some() && !duplicate_comment;
    let status_changes = seg.status != status;
    let changed = status_changes || will_add_comment;

    if !dry_run && changed {
        if status_changes {
            repo.update_segment_status(&segment_id, status)?;
        }
        if let Some(text) = clean_comment {
            if !duplicate_comment {
                let note = SegmentNote {
                    id: Uuid::new_v4(),
                    content: text.to_string(),
                    author: author.map(str::to_string),
                    created_at: Utc::now(),
                    note_type: if status == SegmentStatus::Rejected {
                        NoteType::Warning
                    } else {
                        NoteType::Comment
                    },
                };
                repo.add_segment_note(&segment_id, &note)?;
            }
        }
        // Advance optimistic-concurrency revision so stale clients holding a
        // pre-review snapshot cannot silently overwrite this review decision.
        let conn = db.get()?;
        conn.execute(
            "UPDATE segments SET edit_revision = edit_revision + 1 WHERE id = ?1",
            [segment_id.to_string()],
        )
        .map_err(DbError::from)?;
    }

    Ok(ReviewSetReport {
        segment_id,
        previous_status: seg.status,
        status,
        comment_added: will_add_comment && !dry_run,
        changed: changed && !dry_run,
    })
}

/// Add a structured MQM/LQA issue to a segment. Idempotent on identical open
/// `(category, severity, comment)`.
pub fn add_lqa_issue(
    db: &Database,
    segment_id: Uuid,
    category: LqaCategory,
    severity: LqaSeverity,
    comment: &str,
    author: Option<&str>,
    dry_run: bool,
) -> Result<LqaIssueAddReport> {
    let repo = SegmentRepository::new(db);
    let mut seg = repo
        .get_segment(&segment_id)?
        .ok_or(LqaError::SegmentNotFound(segment_id))?;

    let clean_comment = comment.trim();
    let mut issues = parse_segment_issues(&seg);
    if let Some(existing) = issues.iter().find(|i| {
        !i.resolved
            && i.category == category
            && i.severity == severity
            && i.comment.trim() == clean_comment
    }) {
        return Ok(LqaIssueAddReport {
            segment_id,
            issue: existing.clone(),
            changed: false,
        });
    }

    let issue = LqaIssue {
        id: Uuid::new_v4(),
        category,
        severity,
        penalty_points: severity.penalty_points(),
        comment: clean_comment.to_string(),
        author: author.map(str::to_string),
        resolved: false,
        created_at: Utc::now(),
        resolved_at: None,
    };

    if !dry_run {
        issues.push(issue.clone());
        seg.metadata
            .properties
            .insert(META_LQA_ISSUES_KEY.to_string(), serde_json::to_string(&issues)?);
        write_segment_metadata(db, &seg)?;
    }

    Ok(LqaIssueAddReport {
        segment_id,
        issue,
        changed: !dry_run,
    })
}

/// Resolve (or reopen) an LQA issue on a segment.
pub fn resolve_lqa_issue(
    db: &Database,
    segment_id: Uuid,
    issue_id: Uuid,
    resolved: bool,
    dry_run: bool,
) -> Result<LqaIssueResolveReport> {
    let repo = SegmentRepository::new(db);
    let mut seg = repo
        .get_segment(&segment_id)?
        .ok_or(LqaError::SegmentNotFound(segment_id))?;

    let mut issues = parse_segment_issues(&seg);
    let Some(item) = issues.iter_mut().find(|i| i.id == issue_id) else {
        return Err(LqaError::IssueNotFound(issue_id, segment_id));
    };

    if item.resolved == resolved {
        return Ok(LqaIssueResolveReport {
            segment_id,
            issue_id,
            resolved,
            changed: false,
        });
    }

    if !dry_run {
        item.resolved = resolved;
        item.resolved_at = if resolved { Some(Utc::now()) } else { None };
        seg.metadata
            .properties
            .insert(META_LQA_ISSUES_KEY.to_string(), serde_json::to_string(&issues)?);
        write_segment_metadata(db, &seg)?;
    }

    Ok(LqaIssueResolveReport {
        segment_id,
        issue_id,
        resolved,
        changed: !dry_run,
    })
}

fn count_words(text: &str) -> usize {
    let whitespace_words = text.split_whitespace().count();
    if whitespace_words > 1 {
        whitespace_words
    } else {
        // Fallback for CJK text without spaces: approximate ~2 chars per word.
        let cjk = text
            .chars()
            .filter(|c| ('\u{3040}'..='\u{9FFF}').contains(c))
            .count();
        if cjk > 0 {
            cjk.div_ceil(2)
        } else {
            whitespace_words
        }
    }
}

/// Compute a deterministic MQM/LQA report over a project (or a single file).
pub fn compute_lqa_report(
    db: &Database,
    project_id: Uuid,
    file_id: Option<Uuid>,
    pass_threshold: Option<f64>,
) -> Result<LqaScoreReport> {
    let project_repo = ProjectRepository::new(db);
    project_repo
        .get_project(&project_id)?
        .ok_or(LqaError::ProjectNotFound(project_id))?;

    let seg_repo = SegmentRepository::new(db);
    let segments = match file_id {
        Some(fid) => {
            project_repo
                .get_file(&fid)?
                .ok_or(LqaError::FileNotFound(fid))?;
            seg_repo.list_segments_by_file(&fid)?
        }
        None => seg_repo.list_segments_by_project(&project_id)?,
    };

    let mut total_source_words = 0usize;
    let mut open_issues = 0usize;
    let mut resolved_issues = 0usize;
    let mut weighted_penalty_points = 0u32;
    let mut by_category: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_severity: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_review_status: BTreeMap<String, usize> = BTreeMap::new();
    let mut rows = Vec::new();

    for seg in &segments {
        total_source_words += count_words(&seg.source);
        let status_label = serde_json::to_value(seg.status)
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_else(|| "unknown".into());
        *by_review_status.entry(status_label).or_insert(0) += 1;

        for issue in parse_segment_issues(seg) {
            if issue.resolved {
                resolved_issues += 1;
            } else {
                open_issues += 1;
                weighted_penalty_points =
                    weighted_penalty_points.saturating_add(issue.penalty_points);
                *by_category
                    .entry(issue.category.as_str().to_string())
                    .or_insert(0) += 1;
                *by_severity
                    .entry(issue.severity.as_str().to_string())
                    .or_insert(0) += 1;
            }
            rows.push(LqaReportRow {
                segment_id: seg.id,
                file_id: seg.file_id,
                segment_number: seg.index,
                source: seg.source.clone(),
                target: seg.target.clone(),
                issue,
            });
        }
    }

    let denom = total_source_words.max(1) as f64;
    let raw_score = (100.0 - (weighted_penalty_points as f64 / denom) * 1000.0).clamp(0.0, 100.0);
    let mqm_score = (raw_score * 100.0).round() / 100.0;
    let threshold = pass_threshold.unwrap_or(DEFAULT_PASS_THRESHOLD);

    Ok(LqaScoreReport {
        project_id,
        file_id,
        segments_evaluated: segments.len(),
        total_source_words,
        open_issues,
        resolved_issues,
        weighted_penalty_points,
        mqm_score,
        pass_threshold: threshold,
        passed: mqm_score >= threshold,
        by_category,
        by_severity,
        by_review_status,
        issues: rows,
    })
}

fn csv_escape(s: &str) -> String {
    // Neutralize spreadsheet formula injection (CSV/Excel/Calc DDE & formulas).
    let trimmed_start = s.trim_start_matches([' ', '\t']);
    let dangerous = s.starts_with(['=', '+', '-', '@', '\t', '\r'])
        || trimmed_start.starts_with(['=', '+', '-', '@']);
    let safe = if dangerous {
        format!("'{s}")
    } else {
        s.to_string()
    };
    if safe.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", safe.replace('"', "\"\""))
    } else {
        safe
    }
}

/// Export an LQA/MQM report as `json` or `csv`, refusing `.byron` destinations
/// and symlink targets.
pub fn export_lqa_report(
    db: &Database,
    project_id: Uuid,
    file_id: Option<Uuid>,
    output_path: &Path,
    format: &str,
    pass_threshold: Option<f64>,
    dry_run: bool,
) -> Result<LqaExportReport> {
    let fmt = match format.trim().to_ascii_lowercase().as_str() {
        "json" => "json",
        "csv" => "csv",
        other => {
            return Err(LqaError::InvalidEnum {
                field: "format",
                value: other.to_string(),
            })
        }
    };

    let kit_roots: Vec<PathBuf> = byron_kit::list_kits(db, project_id)
        .unwrap_or_default()
        .into_iter()
        .map(|k| PathBuf::from(k.kit_path))
        .collect();
    byron_kit::refuse_byron_destination(output_path, &kit_roots)
        .map_err(|e| LqaError::ByronGuard(e.to_string()))?;
    if std::fs::symlink_metadata(output_path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        return Err(LqaError::SymlinkDestination(
            output_path.display().to_string(),
        ));
    }

    let report = compute_lqa_report(db, project_id, file_id, pass_threshold)?;
    let content = if fmt == "json" {
        format!("{}\n", serde_json::to_string_pretty(&report)?)
    } else {
        let mut csv = String::from(
            "segment_id,segment_number,category,severity,penalty_points,resolved,author,comment,source,target\n",
        );
        for row in &report.issues {
            csv.push_str(&format!(
                "{},{},{},{},{},{},{},{},{},{}\n",
                row.segment_id,
                row.segment_number,
                row.issue.category.as_str(),
                row.issue.severity.as_str(),
                row.issue.penalty_points,
                row.issue.resolved,
                csv_escape(row.issue.author.as_deref().unwrap_or("")),
                csv_escape(&row.issue.comment),
                csv_escape(&row.source),
                csv_escape(&row.target),
            ));
        }
        csv
    };

    let existing = std::fs::read_to_string(output_path).ok();
    let changed = existing.as_deref() != Some(content.as_str());
    if changed && !dry_run {
        if let Some(parent) = output_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(output_path, &content)?;
    }

    Ok(LqaExportReport {
        output_path: output_path.display().to_string(),
        format: fmt.to_string(),
        open_issues: report.open_issues,
        mqm_score: report.mqm_score,
        passed: report.passed,
        changed: changed && !dry_run,
    })
}
