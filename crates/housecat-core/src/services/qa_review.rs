//! QA findings as a reviewer works through them: each with a stable key,
//! whether it stops a confirm, and whether somebody chose to ignore it and
//! why (journey H-16, "Catch my mistakes before delivery").
//!
//! The checks themselves are [`crate::services::qa`]; this module adds the
//! two things a review needs on top of a list of issues.
//!
//! # Overrides
//!
//! An ignored finding is a row in `qa_overrides`, keyed by the segment and
//! the finding's **key**: a fingerprint over the rule, the message, the spans
//! and the segment's source and target text ([`finding_key`]). So an override
//! survives closing and reopening the project, and applies to the text it was
//! made on and nothing else: edit the target and the finding is a new finding
//! that has to be looked at again. An ignored finding is still reported, with
//! its reason; it just no longer blocks.
//!
//! # Blocking
//!
//! A project's [`QaProfile`] says whether errors (`block_on_error`, on by
//! default) and warnings (`block_on_warning`) block a confirm.
//! [`confirm_blockers`] is the check a confirm makes on the text it is about
//! to store: the findings that would block it and are not ignored. A front
//! end that confirms must refuse when that list is not empty.

use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use uuid::Uuid;

use crate::db::{Commit, Database, DbError, SegmentRepository};
use crate::models::{QaCategory, QaIssue, QaProfile, QaSeverity, Segment, TextSpan};
use crate::services::qa::{self, QaServiceError};

/// Prefix of every finding key, versioning what the fingerprint covers.
pub const FINDING_KEY_VERSION: &str = "qa1";

#[derive(Debug, Error)]
pub enum QaReviewError {
    #[error("{0}")]
    Qa(#[from] QaServiceError),
    #[error("database error: {0}")]
    Database(#[from] DbError),
    #[error("segment not found: {0}")]
    MissingSegment(Uuid),
    #[error("segment {segment_id} has no current finding with key {key}")]
    NotAFinding { segment_id: Uuid, key: String },
    #[error("an override needs a reason")]
    EmptyReason,
}

impl From<rusqlite::Error> for QaReviewError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Database(error.into())
    }
}

/// Why a finding is being ignored, and who said so.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QaOverride {
    pub segment_id: Uuid,
    pub finding_key: String,
    pub rule_id: String,
    pub reason: String,
    pub actor_id: String,
    pub created_at: String,
}

/// One QA finding on one segment, as a review list shows it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Finding {
    pub segment_id: Uuid,
    pub file_id: Uuid,
    /// The segment's position in its file (0-based).
    pub segment_index: u32,
    /// Stable identity of this finding on this text; see [`finding_key`].
    pub key: String,
    pub rule_id: String,
    pub rule_name: String,
    pub category: QaCategory,
    pub severity: QaSeverity,
    pub message: String,
    pub source_span: Option<TextSpan>,
    pub target_span: Option<TextSpan>,
    pub suggestion: Option<String>,
    /// Whether this finding stops a confirm now: the profile blocks its
    /// severity and it is not ignored.
    pub blocking: bool,
    /// The override, when somebody chose to ignore it.
    pub ignored: Option<QaOverride>,
}

/// Whether the profile blocks a confirm on a finding of `severity`.
pub fn severity_blocks(profile: &QaProfile, severity: QaSeverity) -> bool {
    match severity {
        QaSeverity::Error => profile.block_on_error,
        QaSeverity::Warning => profile.block_on_warning,
        QaSeverity::Note => false,
    }
}

/// The key of `issue` found on `segment` as it stands (its source and its
/// current target): `qa1:` and a SHA-256 over the rule, the message, the
/// spans, the source and the target. The same finding on the same text has
/// the same key on every run; any change to the target gives a new key.
pub fn finding_key(segment: &Segment, issue: &QaIssue) -> String {
    let span = |span: &Option<TextSpan>| {
        span.as_ref().map_or_else(|| "-".to_owned(), |span| format!("{}..{}", span.start, span.end))
    };
    let mut hasher = Sha256::new();
    for part in [
        FINDING_KEY_VERSION,
        issue.rule_id.as_str(),
        issue.message.as_str(),
        span(&issue.source_span).as_str(),
        span(&issue.target_span).as_str(),
        segment.source.as_str(),
        segment.target.as_str(),
    ] {
        hasher.update((part.len() as u64).to_le_bytes());
        hasher.update(part.as_bytes());
    }
    format!("{FINDING_KEY_VERSION}:{}", hex::encode(hasher.finalize()))
}

fn finding(segment: &Segment, issue: QaIssue, profile: &QaProfile, ignored: Option<QaOverride>) -> Finding {
    Finding {
        segment_id: segment.id,
        file_id: segment.file_id,
        segment_index: segment.index,
        key: finding_key(segment, &issue),
        blocking: ignored.is_none() && severity_blocks(profile, issue.severity),
        rule_id: issue.rule_id,
        rule_name: issue.rule_name,
        category: issue.category,
        severity: issue.severity,
        message: issue.message,
        source_span: issue.source_span,
        target_span: issue.target_span,
        suggestion: issue.suggestion,
        ignored,
    }
}

fn load_segment(db: &Database, segment_id: &Uuid) -> Result<Segment, QaReviewError> {
    SegmentRepository::new(db)
        .get_segment(segment_id)?
        .ok_or(QaReviewError::MissingSegment(*segment_id))
}

/// The findings on one segment, with its stored target, or as if its target
/// were `target`.
pub fn segment_findings(
    db: &Database,
    segment_id: &Uuid,
    target: Option<&str>,
) -> Result<Vec<Finding>, QaReviewError> {
    let mut segment = load_segment(db, segment_id)?;
    let result = match target {
        Some(target) => {
            segment.target = target.to_owned();
            segment.target_present = true;
            qa::run_segment_qa_with_target(db, segment_id, target, None)?
        }
        None => qa::run_segment_qa(db, segment_id, None)?,
    };
    let profile = qa::project_profile(db, &segment.project_id)?;
    let overrides = project_overrides(db, &segment.project_id)?;
    Ok(result
        .issues
        .into_iter()
        .map(|issue| {
            let key = finding_key(&segment, &issue);
            let ignored = overrides
                .iter()
                .find(|o| o.segment_id == segment.id && o.finding_key == key)
                .cloned();
            finding(&segment, issue, &profile, ignored)
        })
        .collect())
}

/// Every finding in one file, in segment order, from one run over the
/// project (so the batch checks, such as inconsistent translations, are
/// included).
pub fn file_findings(db: &Database, file_id: &Uuid) -> Result<Vec<Finding>, QaReviewError> {
    let segments = SegmentRepository::new(db).list_segments_by_file(file_id)?;
    let Some(project_id) = segments.first().map(|segment| segment.project_id) else {
        return Ok(Vec::new());
    };
    let batch = qa::run_project_qa(db, &project_id, None)?;
    let profile = qa::project_profile(db, &project_id)?;
    let overrides = project_overrides(db, &project_id)?;
    let mut findings = Vec::new();
    for segment in &segments {
        let Some(result) = batch.results.iter().find(|result| result.segment_id == segment.id) else {
            continue;
        };
        for issue in result.issues.iter().cloned() {
            let key = finding_key(segment, &issue);
            let ignored = overrides
                .iter()
                .find(|o| o.segment_id == segment.id && o.finding_key == key)
                .cloned();
            findings.push(finding(segment, issue, &profile, ignored));
        }
    }
    Ok(findings)
}

/// The findings that stop confirming `segment_id` with `target`: those the
/// project's profile blocks on, less the ones somebody ignored on that very
/// text. Empty means the confirm may go ahead.
pub fn confirm_blockers(
    db: &Database,
    segment_id: &Uuid,
    target: &str,
) -> Result<Vec<Finding>, QaReviewError> {
    Ok(segment_findings(db, segment_id, Some(target))?
        .into_iter()
        .filter(|finding| finding.blocking)
        .collect())
}

/// Every override recorded in a project.
pub fn project_overrides(db: &Database, project_id: &Uuid) -> Result<Vec<QaOverride>, QaReviewError> {
    let conn = db.get()?;
    let mut statement = conn.prepare(
        "SELECT segment_id, finding_key, rule_id, reason, actor_id, created_at FROM qa_overrides \
         WHERE project_id = ?1 ORDER BY created_at, segment_id, finding_key",
    )?;
    let rows = statement
        .query_map([project_id.to_string()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows
        .into_iter()
        .filter_map(|(segment, finding_key, rule_id, reason, actor_id, created_at)| {
            Some(QaOverride {
                segment_id: Uuid::parse_str(&segment).ok()?,
                finding_key,
                rule_id,
                reason,
                actor_id,
                created_at,
            })
        })
        .collect())
}

/// What [`ignore_finding`] did.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IgnoreReceipt {
    /// Whether a row was added or its reason changed.
    pub changed: bool,
    pub ignored: QaOverride,
}

/// The current finding of `segment_id` whose key is `key`: from the segment's
/// own checks, or from the batch checks over its file.
fn current_finding(db: &Database, segment_id: &Uuid, key: &str) -> Result<Finding, QaReviewError> {
    if let Some(found) = segment_findings(db, segment_id, None)?.into_iter().find(|f| f.key == key) {
        return Ok(found);
    }
    let segment = load_segment(db, segment_id)?;
    file_findings(db, &segment.file_id)?
        .into_iter()
        .find(|f| f.segment_id == *segment_id && f.key == key)
        .ok_or_else(|| QaReviewError::NotAFinding { segment_id: *segment_id, key: key.to_owned() })
}

/// Ignore one current finding, with a reason, by `actor`. The natural key is
/// the segment and the finding key: ignoring it again with the same reason
/// changes nothing; with another reason, the reason is replaced. Refused for
/// a key that is not a finding of the segment's text as stored now.
pub fn ignore_finding(
    db: &Database,
    segment_id: &Uuid,
    key: &str,
    reason: &str,
    actor: &str,
    commit: Commit,
) -> Result<IgnoreReceipt, QaReviewError> {
    let reason = reason.trim();
    if reason.is_empty() {
        return Err(QaReviewError::EmptyReason);
    }
    let found = current_finding(db, segment_id, key)?;
    let segment = load_segment(db, segment_id)?;
    let mut conn = db.get()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let existing: Option<QaOverride> = tx
        .query_row(
            "SELECT rule_id, reason, actor_id, created_at FROM qa_overrides \
             WHERE segment_id = ?1 AND finding_key = ?2",
            params![segment_id.to_string(), key],
            |row| {
                Ok(QaOverride {
                    segment_id: *segment_id,
                    finding_key: key.to_owned(),
                    rule_id: row.get(0)?,
                    reason: row.get(1)?,
                    actor_id: row.get(2)?,
                    created_at: row.get(3)?,
                })
            },
        )
        .optional()?;
    if let Some(existing) = existing.as_ref().filter(|existing| existing.reason == reason) {
        let receipt = IgnoreReceipt { changed: false, ignored: existing.clone() };
        commit.finish(tx)?;
        return Ok(receipt);
    }
    let ignored = QaOverride {
        segment_id: *segment_id,
        finding_key: key.to_owned(),
        rule_id: found.rule_id,
        reason: reason.to_owned(),
        actor_id: actor.to_owned(),
        created_at: chrono::Utc::now().to_rfc3339(),
    };
    tx.execute(
        "INSERT INTO qa_overrides (project_id, segment_id, finding_key, rule_id, reason, actor_id, created_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) \
         ON CONFLICT (segment_id, finding_key) DO UPDATE SET \
         reason = excluded.reason, actor_id = excluded.actor_id, created_at = excluded.created_at",
        params![
            segment.project_id.to_string(),
            segment_id.to_string(),
            key,
            ignored.rule_id,
            ignored.reason,
            ignored.actor_id,
            ignored.created_at,
        ],
    )?;
    commit.finish(tx)?;
    Ok(IgnoreReceipt { changed: true, ignored })
}

/// Stop ignoring a finding. Returns whether an override was removed; one
/// that is not there is `false`, not an error.
pub fn restore_finding(
    db: &Database,
    segment_id: &Uuid,
    key: &str,
    commit: Commit,
) -> Result<bool, QaReviewError> {
    load_segment(db, segment_id)?;
    let mut conn = db.get()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let removed = tx.execute(
        "DELETE FROM qa_overrides WHERE segment_id = ?1 AND finding_key = ?2",
        params![segment_id.to_string(), key],
    )?;
    commit.finish(tx)?;
    Ok(removed > 0)
}

#[cfg(test)]
#[path = "qa/qa_review_tests.rs"]
mod qa_review_tests;
