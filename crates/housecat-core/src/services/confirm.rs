//! Confirming a segment, and teaching the project memory what it confirmed.
//!
//! `services::tm_write::confirm_to_tm_in_tx` has been the accepted transaction
//! participant for a confirm since L04-05's first slice, and had no caller:
//! confirming a segment set a status and stopped, so the central loop of a CAT
//! tool — translate, confirm, reuse — did not close. This module is that
//! caller, and it is the *only* one: the desktop command, the CLI subcommand
//! and the MCP tool are three thin front ends over [`confirm_segment`].
//!
//! # One transaction
//!
//! The status change and the learned unit commit together or not at all. The
//! lane's rule — *"a rejected confirmation must not create a learned unit"* —
//! is only true if the converse is true too, so a failure in the TM write
//! rolls the status back with it. `a_failed_tm_write_rolls_back_the_status`
//! asserts that on rows, not on a return value.
//!
//! # The policy is resolved, never assumed
//!
//! [`resolve_policy`] decides the destination from the project's own links.
//! Eligible means [`TmType::Project`] **and** not `read_only` in
//! `project_tm_links`; the lowest priority wins. A `Master` memory is the
//! translator's career corpus and a `Reference` memory is somebody else's
//! work: neither is ever taught by a confirm, whatever a link says. A project
//! with no eligible memory confirms successfully and learns nothing,
//! explicitly — the receipt names [`NotLearned::NoEligibleProjectTm`] — rather
//! than falling back to some other memory.
//!
//! A caller may also name a destination outright, and then it is checked
//! rather than chosen: naming a Master, an unlinked or a read-only memory is
//! an error and the confirm does not happen at all.
//!
//! # Presence is a pair
//!
//! A confirmed target that is present-empty (`("", true)`) is a deliberate
//! empty translation. The participant refuses to learn a blank unit, and it is
//! right to; but that refusal must not fail the confirm, because the confirm
//! is a legitimate act. So this service decides *before* opening the
//! transaction that there is nothing to learn, passes
//! [`ConfirmTmPolicy::None`], and reports [`NotLearned::EmptyTarget`].
//! Presence is never derived from text emptiness: `target_present` is read
//! from the row and carried through.

use rusqlite::{OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db::tm_repo::{self, ProjectTmLink};
use crate::db::{Database, DbError, SegmentRepository};
use crate::models::{ActorId, OperationId, RevisionToken, SegmentStatus, TmType, VoiceScope};
use crate::services::tm_write::{
    self, ConfirmTmPolicy, ConfirmedSegment, TmWriteError, TmWriteReceipt,
};
use crate::services::voice::{self, VoiceError};

// ============================================================
// Policy resolution (item 2)
// ============================================================

/// Why a confirm that succeeded nonetheless taught nothing.
///
/// Every one of these is a legitimate confirm. An *illegitimate* one is an
/// error, not a reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotLearned {
    /// The project has no linked memory that is both [`TmType::Project`] and
    /// writable. Nothing is invented and nothing else is written to.
    NoEligibleProjectTm,
    /// The confirmed target is absent, empty or blank. A present-empty target
    /// is a deliberate silence, not a translation to reuse.
    EmptyTarget,
    /// The segment has no source text, so there would be nothing to match
    /// against.
    EmptySource,
}

/// Which memory a confirm in this project teaches, decided from the project's
/// links alone.
///
/// Returns the policy and, when it is [`ConfirmTmPolicy::None`], why. The
/// rule, in full:
///
/// - the memory must be [`TmType::Project`] — `Master` is the career corpus
///   and `Reference` is read-only by nature;
/// - the `project_tm_links` row must not be `read_only`;
/// - among those, the lowest `priority` wins, ties broken by id, because
///   [`tm_repo::list_project_tm_links`] returns them in that order.
pub fn resolve_policy(links: &[ProjectTmLink]) -> (ConfirmTmPolicy, Option<NotLearned>) {
    match links
        .iter()
        .find(|link| link.tm_type == TmType::Project && !link.read_only)
    {
        Some(link) => (ConfirmTmPolicy::ProjectResource { tm_id: link.tm_id }, None),
        None => (ConfirmTmPolicy::None, Some(NotLearned::NoEligibleProjectTm)),
    }
}

// ============================================================
// The service (item 1)
// ============================================================

/// Errors from confirming a segment.
#[derive(Debug, thiserror::Error)]
pub enum ConfirmError {
    /// A repository call failed.
    #[error(transparent)]
    Database(#[from] DbError),

    /// A raw SQLite failure from a read or write this service performs on its
    /// own transaction.
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),

    /// Resolving the segment's voice scope failed.
    #[error(transparent)]
    Voice(#[from] VoiceError),

    /// The TM write refused the confirm. The transaction is rolled back, so
    /// the status change did not happen either.
    #[error(transparent)]
    TmWrite(#[from] TmWriteError),

    /// No such segment.
    #[error("Segment {0} not found")]
    SegmentNotFound(Uuid),

    /// The segment is locked; a locked segment does not change status.
    #[error("Segment {0} is locked")]
    SegmentLocked(Uuid),

    /// The caller presented a revision the segment no longer has. Its read is
    /// stale; nothing was written.
    #[error("Segment {segment_id} is at revision {actual}, not {expected}")]
    RevisionConflict {
        /// The segment.
        segment_id: Uuid,
        /// What the caller presented.
        expected: i64,
        /// What the row actually holds.
        actual: i64,
    },

    /// The revision counter cannot be incremented any further.
    #[error("Revision token overflow for segment {0}")]
    RevisionOverflow(Uuid),
}

/// A request to confirm one segment.
#[derive(Debug, Clone)]
pub struct ConfirmRequest {
    /// The segment to confirm.
    pub segment_id: Uuid,
    /// Who is confirming; recorded on the learned unit as `created_by`.
    pub actor_id: ActorId,
    /// Stable identity for this attempt, recorded as `confirm.operation_id`.
    pub operation_id: OperationId,
    /// The revision the caller's read was based on. `None` means "whatever
    /// the row holds now" — the behaviour the desktop `confirm_segment`
    /// command has always had, which takes no revision.
    pub expected_revision: Option<RevisionToken>,
    /// Destination override. `None` — the normal case — resolves the
    /// destination from the project's links through [`resolve_policy`]. When
    /// set, the named memory is *checked*, not chosen: an ineligible one is
    /// an error and the confirm does not happen.
    pub policy: Option<ConfirmTmPolicy>,
}

/// What a confirm did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfirmReceipt {
    /// The attempt this receipt belongs to. Echoed so an adapter that
    /// generated the id (the CLI does, when one is not supplied) can print it
    /// for a retry, and so the receipt can be matched to the
    /// `confirm.operation_id` property on the unit.
    pub operation_id: OperationId,
    /// The segment confirmed.
    pub segment_id: Uuid,
    /// Its revision after the confirm.
    pub revision: RevisionToken,
    /// Its status after the confirm.
    pub status: SegmentStatus,
    /// Whether the status actually moved. A confirm of an already-reviewed
    /// segment is not an error; it just changes nothing.
    pub status_changed: bool,
    /// The unit the confirm produced or found, when one was.
    pub tm: Option<TmWriteReceipt>,
    /// Whether a *new* unit was created. `false` both when nothing was
    /// learned and when an identical unit already existed.
    pub learned: bool,
    /// Why nothing was learned, when nothing was.
    pub not_learned: Option<NotLearned>,
}

/// What the segment row holds, as this service needs it.
struct SegmentFacts {
    project_id: Uuid,
    file_id: Uuid,
    index: i64,
    source: String,
    target: String,
    target_present: bool,
    status: SegmentStatus,
    locked: bool,
    revision: i64,
}

/// Read the columns a confirm needs, on the caller's connection.
fn read_segment(
    conn: &rusqlite::Connection,
    segment_id: &Uuid,
) -> Result<Option<SegmentFacts>, rusqlite::Error> {
    conn.query_row(
        r#"
        SELECT project_id, file_id, idx, source, target, target_present,
               status, locked, edit_revision
        FROM segments WHERE id = ?
        "#,
        [segment_id.to_string()],
        |row| {
            Ok(SegmentFacts {
                project_id: Uuid::parse_str(&row.get::<_, String>(0)?)
                    .unwrap_or_else(|_| Uuid::nil()),
                file_id: Uuid::parse_str(&row.get::<_, String>(1)?)
                    .unwrap_or_else(|_| Uuid::nil()),
                index: row.get(2)?,
                source: row.get(3)?,
                target: row.get(4)?,
                // Presence is a column, never an inference from the text.
                target_present: row.get::<_, i64>(5)? != 0,
                status: status_from_str(&row.get::<_, String>(6)?),
                locked: row.get::<_, i64>(7)? != 0,
                revision: row.get(8)?,
            })
        },
    )
    .optional()
}

/// The source text of the segment at `idx` in the same file, if there is one.
fn neighbour_source(
    conn: &rusqlite::Connection,
    file_id: &Uuid,
    idx: i64,
) -> Result<Option<String>, rusqlite::Error> {
    if idx < 0 {
        return Ok(None);
    }
    conn.query_row(
        "SELECT source FROM segments WHERE file_id = ? AND idx = ?",
        rusqlite::params![file_id.to_string(), idx],
        |row| row.get::<_, String>(0),
    )
    .optional()
}

fn status_from_str(s: &str) -> SegmentStatus {
    match s {
        "translated" => SegmentStatus::Translated,
        "reviewed" => SegmentStatus::Reviewed,
        "approved" => SegmentStatus::Approved,
        "rejected" => SegmentStatus::Rejected,
        _ => SegmentStatus::Draft,
    }
}

fn status_to_str(status: SegmentStatus) -> &'static str {
    match status {
        SegmentStatus::Draft => "draft",
        SegmentStatus::Translated => "translated",
        SegmentStatus::Reviewed => "reviewed",
        SegmentStatus::Approved => "approved",
        SegmentStatus::Rejected => "rejected",
    }
}

/// The status a confirm moves a segment to.
pub const CONFIRMED_STATUS: SegmentStatus = SegmentStatus::Reviewed;

/// Confirm a segment: mark it reviewed and teach the project memory what it
/// says, in one transaction.
pub fn confirm_segment(
    db: &Database,
    request: &ConfirmRequest,
) -> Result<ConfirmReceipt, ConfirmError> {
    confirm_segment_with_failpoint(db, request, None)
}

/// Test seam: runs inside the transaction, after the status change and the TM
/// write, before the commit. A failure here must take both writes with it.
type FailPoint<'a> = &'a dyn Fn() -> Result<(), ConfirmError>;

pub(crate) fn confirm_segment_with_failpoint(
    db: &Database,
    request: &ConfirmRequest,
    before_commit: Option<FailPoint<'_>>,
) -> Result<ConfirmReceipt, ConfirmError> {
    // The voice scope must be resolved before the transaction opens:
    // `voice::scope_for_segment` takes a fresh pooled connection, which a
    // caller holding the pool's only connection cannot let it do
    // (`tm_write.rs` documents exactly this). It wants a full `Segment` row,
    // so this is the one read performed off the transaction.
    let segment_row = SegmentRepository::new(db)
        .get_segment(&request.segment_id)?
        .ok_or(ConfirmError::SegmentNotFound(request.segment_id))?;
    let scope = voice::scope_for_segment(db, &segment_row)?;

    let mut conn = db.get()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;

    let receipt = confirm_in_tx(&tx, request, scope, before_commit)?;
    tx.commit()?;
    Ok(receipt)
}

/// The whole confirm, on one transaction. Every `?` here drops `tx` without
/// committing, which is what makes the status change and the unit atomic.
fn confirm_in_tx(
    tx: &Transaction<'_>,
    request: &ConfirmRequest,
    scope: VoiceScope,
    before_commit: Option<FailPoint<'_>>,
) -> Result<ConfirmReceipt, ConfirmError> {
    let segment = read_segment(tx, &request.segment_id)?
        .ok_or(ConfirmError::SegmentNotFound(request.segment_id))?;

    if let Some(expected) = request.expected_revision {
        if expected.0 != segment.revision {
            return Err(ConfirmError::RevisionConflict {
                segment_id: request.segment_id,
                expected: expected.0,
                actual: segment.revision,
            });
        }
    }
    if segment.locked {
        return Err(ConfirmError::SegmentLocked(request.segment_id));
    }

    // 1. The status change. A segment already at the confirmed status keeps
    //    its revision: nothing moved, so nothing is a new fact.
    let status_changed = segment.status != CONFIRMED_STATUS;
    let revision = if status_changed {
        let next = segment
            .revision
            .checked_add(1)
            .ok_or(ConfirmError::RevisionOverflow(request.segment_id))?;
        let changed = tx.execute(
            r#"
            UPDATE segments
            SET status = ?, edit_revision = ?, modified_by = ?,
                modified_at = strftime('%Y-%m-%dT%H:%M:%SZ','now')
            WHERE id = ? AND edit_revision = ?
            "#,
            rusqlite::params![
                status_to_str(CONFIRMED_STATUS),
                next,
                request.actor_id.0,
                request.segment_id.to_string(),
                segment.revision,
            ],
        )?;
        if changed != 1 {
            // The IMMEDIATE lock excludes any concurrent writer, so this is
            // corruption rather than contention; fail closed.
            return Err(ConfirmError::RevisionConflict {
                segment_id: request.segment_id,
                expected: segment.revision,
                actual: segment.revision,
            });
        }
        next
    } else {
        segment.revision
    };

    // 2. What may be learned, and where. Both questions are answered before
    //    the participant is called, because the participant's refusals are
    //    errors and two of the answers here are not.
    let mut not_learned = None;
    let policy = match &request.policy {
        // An explicit destination is checked by the participant, not chosen
        // here: naming a Master or a read-only memory must fail the confirm.
        Some(explicit) => explicit.clone(),
        None => {
            let links = tm_repo::list_project_tm_links(tx, &segment.project_id)?;
            let (policy, reason) = resolve_policy(&links);
            not_learned = reason;
            policy
        }
    };

    // Presence is a pair: `("", true)` is a deliberate empty translation, and
    // it is as unlearnable as an absent one — but the confirm itself stands.
    let nothing_to_learn = if !segment.target_present || segment.target.trim().is_empty() {
        Some(NotLearned::EmptyTarget)
    } else if segment.source.trim().is_empty() {
        Some(NotLearned::EmptySource)
    } else {
        None
    };
    let policy = match nothing_to_learn {
        Some(reason) if request.policy.is_none() => {
            not_learned = Some(reason);
            ConfirmTmPolicy::None
        }
        // A caller that named a destination outright asked for the
        // participant's answer, and gets it — including its refusal.
        _ => policy,
    };

    // 3. The participant, on this transaction. The neighbours' source is what
    //    makes the unit eligible for a later 101%/102% context match.
    let context_prev = neighbour_source(tx, &segment.file_id, segment.index - 1)?;
    let context_next = neighbour_source(tx, &segment.file_id, segment.index + 1)?;
    let tm = tm_write::confirm_to_tm_in_tx(
        tx,
        &ConfirmedSegment {
            segment_id: request.segment_id,
            project_id: segment.project_id,
            file_id: segment.file_id,
            revision: RevisionToken(revision),
            source: &segment.source,
            target: &segment.target,
            target_present: segment.target_present,
            context_prev: context_prev.as_deref(),
            context_next: context_next.as_deref(),
            voice: scope,
        },
        &policy,
        request.operation_id,
        &request.actor_id,
    )?;

    if let Some(failpoint) = before_commit {
        failpoint()?;
    }

    let learned = tm.as_ref().is_some_and(|r| r.created);
    Ok(ConfirmReceipt {
        operation_id: request.operation_id,
        segment_id: request.segment_id,
        revision: RevisionToken(revision),
        status: CONFIRMED_STATUS,
        status_changed,
        tm,
        learned,
        not_learned,
    })
}

#[cfg(test)]
#[path = "confirm_tests.rs"]
mod tests;
