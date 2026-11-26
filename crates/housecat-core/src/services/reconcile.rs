//! Reconciling a project file against an updated source, without losing work.
//!
//! A translator receives a new version of a source file. That is the most
//! ordinary event in the profession, and until this module existed the only
//! thing HouseCat could do with it was delete every segment in the file and
//! insert freshly minted ones: targets, presence, notes, locks, statuses,
//! speakers, phases and — through `segment_revisions`' `ON DELETE CASCADE` —
//! the entire per-segment version history. The delete and the insert were not
//! even one transaction, and nothing was written to the operation ledger, so
//! the destruction was invisible to recovery and could not be undone.
//!
//! This is the lane's *reconciliation path*. The desktop command, the CLI
//! subcommand and the MCP tool are three thin callers of
//! [`reconcile_file`]; there is no second implementation to drift.
//!
//! # Identity, not position
//!
//! An updated source is usually reordered. Matching by index would hand every
//! translation to the wrong unit, so incoming units are matched to stored
//! segments in three passes:
//!
//! 1. **The parser-supplied external id** ([`crate::parser::ParsedSegment::id`],
//!    stored as `SegmentMetadata::original_id`) — but only for the formats
//!    whose id is genuinely a name rather than a place, and only when the id
//!    is unique on both sides. See [`external_id_is_stable`].
//! 2. **Exact source text**, greedily in file order, among what pass 1 left.
//! 3. **Position**, and *only* between units that neither side could name.
//!    A unit whose format does give stable ids and whose id matched nothing
//!    is genuinely new; pairing it positionally with a genuinely removed unit
//!    would move one translation onto a different string.
//!
//! # What survives
//!
//! For a matched unit whose source text is unchanged: the segment id, the
//! `(target, target_present)` pair exactly, status, notes, `locked`,
//! `staged`, `match_info`, `speaker_id`/`speaker_source`,
//! `phase_id`/`phase_source`, `edit_revision`, and every `segment_revisions`
//! row — the row is *updated in place*, never deleted and reinserted, so the
//! cascade never fires.
//!
//! For a matched unit whose source text **changed**: the same, except the
//! source is updated, the status moves to [`SegmentStatus::Rejected`] and a
//! warning note records the source it was translated against. See
//! [`CHANGED_SOURCE_STATUS`].
//!
//! For a unit that left the source: nothing is silently destroyed. A unit
//! carrying translator work is retained in the ledger's `before_json` before
//! its row goes — `operation_changes` has no foreign key to `segments`, so
//! the retained record and its `segment_revisions` rows outlive the segment.
//! A never-translated unit is simply removed.
//!
//! # One transaction, one ledger operation
//!
//! Everything above happens inside one `IMMEDIATE` transaction that also
//! writes one `operations` row and one `operation_changes` row per affected
//! segment. A failure at any point leaves the project exactly as it was.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rusqlite::{params, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db::operation_repo::status_to_db;
use crate::db::{
    Commit, Database, DbError, OperationRepoError, OperationRepository, SegmentRepository,
};
use crate::models::{
    ActorId, ApplyOutcome, AttributionSource, FileFormat, MatchInfo, NoteType, OperationId,
    PhaseSource, Segment, SegmentMetadata, SegmentNote, SegmentStatus,
};
use crate::parser::{parse_file_by_format, ParsedFile, ParsedSegment};
use crate::services::edit::{insert_outcome, sha256, ProvenanceScope};

/// The operation kind written to the ledger for a reconciliation.
pub const RECONCILE_OPERATION_KIND: &str = "reconcile_file";

/// Schema tag for the canonical reconcile request.
pub const RECONCILE_REQUEST_SCHEMA: i64 = 1;

/// The status a unit whose **source text changed** is moved to.
///
/// [`SegmentStatus`] offers Draft, Translated, Reviewed, Approved and
/// Rejected, and only one of them means *there is a translation here and it
/// needs a human*. `Draft` would claim the unit is untranslated and throw the
/// translator's work out of every "translated" count; `Translated` and above
/// would claim the target is still current, which is exactly the silence this
/// requirement forbids. `Rejected` is documented in the model as
/// "Rejected - needs revision", and `SegmentRepository::get_project_stats`
/// already counts it as translated (`status != 'draft'`) but *not* as
/// reviewed or approved — which is precisely the accounting a changed source
/// deserves. No schema change is needed and no status is invented.
pub const CHANGED_SOURCE_STATUS: SegmentStatus = SegmentStatus::Rejected;

/// Does this format's [`ParsedSegment::id`] name a unit, or locate one?
///
/// Only a *name* may be trusted across a reordered file. The survey behind
/// this table is per-parser; the assignment site is named for each.
///
/// | Format | `ParsedSegment.id` | Stable? |
/// |---|---|---|
/// | `Xliff` / `Xliff2` | `<trans-unit id>` / `<segment id>` (falling back to `<unit id>`) | **yes** |
/// | `SdlXliff` | the preserved binding's `mrk` mid, else the trans-unit id | **yes** |
/// | `Po` | `msgctxt`, and `None` for a context-less entry | **yes when present** |
/// | `Json` | the flattened dotted key | **yes** |
/// | `Properties` | the property key | **yes** |
/// | `Resx` | `<data name>` | **yes** |
/// | `AndroidXml` | `<string name>`, `name[i]`, `name:quantity` | **yes** |
/// | `Lua` | the table key | **yes** |
/// | `Csv` | the configured id column, `None` when unconfigured | **yes when present** |
/// | `Xlsx` | a header-matched column — but the aliases include `index`, `line`, `line number` | **no**: indistinguishable from a position |
/// | `Srt` | the cue number, which renumbers on reorder | no |
/// | `Vtt` | the cue identifier *if the cue has one*, else a running index | no: the same file mixes both |
/// | `Yaml` | a running scalar counter (the key lives in `context`) | no |
/// | `Markdown` | a running segment counter | no |
/// | `Docx` (legacy string path) | `format!("{}", i + 1)` | no |
/// | `Docx` (preserved) | `None` — identity is the unit binding, not the id | n/a |
/// | `Txt` | `None` (the line number lives in `properties`) | no |
///
/// A format that answers `false` here is reconciled by source text and then
/// by position, which is the right answer for a subtitle track or a Markdown
/// document: there is no name to match on, so the text is the strongest
/// identity available.
pub fn external_id_is_stable(format: FileFormat) -> bool {
    matches!(
        format,
        FileFormat::Xliff
            | FileFormat::Xliff2
            | FileFormat::SdlXliff
            | FileFormat::Po
            | FileFormat::Json
            | FileFormat::Properties
            | FileFormat::Resx
            | FileFormat::AndroidXml
            | FileFormat::Lua
            | FileFormat::Csv
    )
}

// ============================================================
// Errors
// ============================================================

/// Why a reconciliation could not happen. Every one of these is raised before
/// or inside the transaction, and the transaction is never committed on one.
#[derive(Debug, thiserror::Error)]
pub enum ReconcileError {
    #[error(transparent)]
    Database(#[from] DbError),

    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),

    #[error(transparent)]
    Repository(#[from] OperationRepoError),

    #[error("reconcile serialization failed: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("parsing the updated source failed: {0}")]
    Parse(#[from] crate::parser::ParserError),

    #[error("the edit journal refused the reconciliation: {0}")]
    Edit(#[from] crate::services::edit::EditServiceError),

    #[error("File {0} not found")]
    FileNotFound(Uuid),

    #[error("Project {0} not found")]
    ProjectNotFound(Uuid),

    /// The asset store refused the record of the file's new source bytes.
    /// Nothing is written.
    #[error("recording the updated source failed: {0}")]
    SourceRecord(#[from] crate::db::archive_store::ArchiveStoreError),

    /// The file was not the same before and after it was parsed. Nothing is
    /// written.
    #[error("{0} changed while it was being read; reimport it once it is no longer being written")]
    SourceChanged(PathBuf),

    /// The file the project recorded is not on disk. Nothing is written; the
    /// stored segments are the only copy and they are left alone.
    #[error("the imported file is unavailable at {0}")]
    SourceUnavailable(PathBuf),

    /// A preserved DOCX cannot be reconciled by this service. See
    /// [`refuse_preserved_docx`] for the reason, which is about document
    /// epochs, not about reconciliation being absent.
    #[error("{0}")]
    DocxEpoch(String),

    /// The file's DOCX rows disagree with each other; nothing is guessed.
    #[error("{0}")]
    DocxInconsistent(String),

    /// The operation id is already bound to a different canonical request.
    #[error("operation ID {} is already bound to a different canonical request", .0.0)]
    OperationIdReused(OperationId),

    /// A restore named a segment no reconciliation set aside from this file.
    #[error(
        "segment {segment_id} was not set aside from file {file_id}; list what can be restored with `file set-aside {file_id}`"
    )]
    NotSetAside { segment_id: Uuid, file_id: Uuid },
}

impl ReconcileError {
    /// A stable machine code, so the three adapters report the same thing.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Database(_) | Self::Sqlite(_) | Self::Repository(_) => "database",
            Self::Serialization(_) => "serialization",
            Self::Parse(_) => "parse_failed",
            Self::Edit(_) => "journal_refused",
            Self::FileNotFound(_) => "file_not_found",
            Self::ProjectNotFound(_) => "project_not_found",
            Self::SourceUnavailable(_) => "source_unavailable",
            Self::SourceRecord(_) => "source_record_failed",
            Self::SourceChanged(_) => "source_changed",
            Self::DocxEpoch(_) => "docx_reimport_unavailable",
            Self::DocxInconsistent(_) => "inconsistent",
            Self::OperationIdReused(_) => "operation_id_reused",
            Self::NotSetAside { .. } => "not_set_aside",
        }
    }
}

// ============================================================
// Request, receipt, and the retained record
// ============================================================

/// A request to reconcile one project file against the source on disk.
#[derive(Debug, Clone)]
pub struct ReconcileRequest {
    /// The project file to reconcile.
    pub file_id: Uuid,
    /// Who asked; recorded on the ledger operation.
    pub actor_id: ActorId,
    /// Stable identity for this attempt. Replaying it returns the stored
    /// outcome instead of reconciling twice.
    pub operation_id: OperationId,
}

/// How one incoming unit was resolved against the stored segments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchedBy {
    /// The parser-supplied external id, unique on both sides.
    ExternalId,
    /// Exact source text.
    SourceText,
    /// Position, between two units neither side could name.
    Position,
    /// Nothing matched: the unit is new.
    New,
}

/// What one reconciliation did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconcileReceipt {
    /// The attempt this receipt belongs to.
    pub operation_id: OperationId,
    /// The file reconciled.
    pub file_id: Uuid,
    /// Its filename, so an adapter need not read the row again.
    pub filename: String,
    /// The language pair the updated source declared, when it declares one.
    pub source_lang: Option<String>,
    /// See [`ReconcileReceipt::source_lang`].
    pub target_lang: Option<String>,
    /// How many units the new source has.
    pub segment_count: usize,
    /// Matched units whose source text is unchanged. Everything they carried
    /// is still theirs.
    pub preserved: usize,
    /// Matched units whose source text changed: target kept, status moved to
    /// [`CHANGED_SOURCE_STATUS`].
    pub changed_source: usize,
    /// Units the new source added, inserted with an absent target `("", 0)`.
    pub added: usize,
    /// Units that left the source carrying translator work. Their rows are
    /// gone; their full record is retained in the ledger.
    pub removed_retained: usize,
    /// Units that left the source carrying nothing. Removed outright.
    pub removed_empty: usize,
    /// How each surviving unit was matched, keyed by segment id. Ordered by
    /// the new file order.
    pub matches: Vec<(Uuid, MatchedBy)>,
    /// How many segment rows the reconciliation wrote: every unit added,
    /// removed or re-sourced, and every preserved unit whose stored row
    /// differs afterwards (it moved, or the file now carries other metadata
    /// for it). Zero means the file's segments are exactly as they were.
    /// Absent from receipts recorded before this field existed.
    #[serde(default)]
    pub rows_changed: usize,
}

/// One `segment_revisions` row, retained verbatim beside a removed segment.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetainedRevision {
    pub id: Uuid,
    pub version: i64,
    pub target_text: String,
    pub target_present: bool,
    pub source_type: String,
    pub character_card_id: Option<String>,
    pub prompt_id: Option<String>,
    pub notes: Option<String>,
    pub created_at: String,
    pub created_by: Option<String>,
    pub operation_id: Option<String>,
    pub edit_revision: Option<i64>,
}

/// A complete segment record, as written to `operation_changes`.
///
/// Deliberately a superset of `SegmentSnapshotV2`: reconciliation moves
/// `idx`, rewrites `source` and removes rows outright, none of which that
/// snapshot can express, and a retained removal is only recoverable if the
/// record is complete enough to reinsert.
///
/// `MatchInfo`, `SegmentNote` and `SegmentMetadata` are not `Eq`, so
/// "did this row change?" is asked on the canonical JSON, exactly as the edit
/// service asks it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReconciledSegment {
    pub segment_id: Uuid,
    pub file_id: Uuid,
    pub project_id: Uuid,
    pub idx: i64,
    pub source: String,
    pub target: String,
    pub target_present: bool,
    pub status: SegmentStatus,
    pub locked: bool,
    pub staged: bool,
    pub match_info: Option<MatchInfo>,
    pub notes: Vec<SegmentNote>,
    pub metadata: SegmentMetadata,
    pub speaker_raw: Option<String>,
    pub speaker_id: Option<Uuid>,
    pub speaker_source: Option<AttributionSource>,
    pub phase_id: Option<Uuid>,
    pub phase_source: Option<PhaseSource>,
    pub revision: i64,
    /// The segment's version history, retained only on a removal — where the
    /// `ON DELETE CASCADE` would otherwise destroy it and leave no copy
    /// anywhere.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub revisions: Vec<RetainedRevision>,
}

impl ReconciledSegment {
    fn from_segment(segment: &Segment) -> Self {
        Self {
            segment_id: segment.id,
            file_id: segment.file_id,
            project_id: segment.project_id,
            idx: segment.index as i64,
            source: segment.source.clone(),
            target: segment.target.clone(),
            target_present: segment.target_present,
            status: segment.status,
            locked: segment.locked,
            staged: segment.staged,
            match_info: segment.match_info.clone(),
            notes: segment.notes.clone(),
            metadata: segment.metadata.clone(),
            speaker_raw: segment.speaker_raw.clone(),
            speaker_id: segment.speaker_id,
            speaker_source: segment.speaker_source,
            phase_id: segment.phase_id,
            phase_source: segment.phase_source,
            revision: segment.revision,
            revisions: Vec::new(),
        }
    }

    /// Does this unit carry anything a translator would mind losing?
    ///
    /// Presence is a pair: a present-empty target `("", true)` is a
    /// deliberate empty translation and counts as work, which is why this
    /// asks `target_present` and never `target.is_empty()`.
    fn carries_work(&self) -> bool {
        self.target_present
            || self.locked
            || self.staged
            || !self.notes.is_empty()
            || self.status != SegmentStatus::Draft
            || self.match_info.is_some()
            || self.speaker_id.is_some()
            || self.phase_id.is_some()
            || !self.revisions.is_empty()
    }
}

// ============================================================
// The service
// ============================================================

/// The canonical request bytes, hashed into the ledger row.
#[derive(Serialize)]
struct CanonicalReconcileRequest<'a> {
    request_schema: i64,
    kind: &'static str,
    actor_id: &'a ActorId,
    file_id: Uuid,
    /// A digest of the parsed source, so replaying an operation id against a
    /// *different* source is `operation_id_reused` rather than a silent
    /// second reconciliation.
    source_sha256: &'a str,
}

/// Reconcile a project file against the source currently on disk.
pub fn reconcile_file(
    db: &Database,
    request: &ReconcileRequest,
) -> Result<ReconcileReceipt, ReconcileError> {
    reconcile_file_with_failpoint(db, request, None, Commit::Write)
}

/// [`reconcile_file`], kept or rolled back. With [`Commit::RollBack`] the
/// whole reconciliation runs on its transaction, which is then dropped: the
/// receipt says what a reimport would do and nothing is written.
pub fn reconcile_file_with(
    db: &Database,
    request: &ReconcileRequest,
    commit: Commit,
) -> Result<ReconcileReceipt, ReconcileError> {
    reconcile_file_with_failpoint(db, request, None, commit)
}

/// Test seam: runs inside the transaction, after every write and before the
/// commit. A failure here must leave the project byte-identical.
type FailPoint<'a> = &'a dyn Fn() -> Result<(), ReconcileError>;

pub(crate) fn reconcile_file_with_failpoint(
    db: &Database,
    request: &ReconcileRequest,
    before_commit: Option<FailPoint<'_>>,
    commit: Commit,
) -> Result<ReconcileReceipt, ReconcileError> {
    // Everything that touches the filesystem happens before the transaction
    // opens: an IMMEDIATE lock held across a parse would block every other
    // writer for as long as the disk takes.
    let (file, project_path) = load_file_and_project(db, request.file_id)?;
    if file.format == FileFormat::Docx {
        return Err(refuse_preserved_docx(db, request.file_id));
    }
    let source_path = project_path.join(&file.relative_path);
    if !source_path.exists() {
        return Err(ReconcileError::SourceUnavailable(source_path));
    }
    // The parser reads the path itself. The bytes recorded as the file's
    // source are read before the parse and again after it, and only when
    // both reads agree are they known to be what was parsed.
    let source_bytes = std::fs::read(&source_path).map_err(|_| ReconcileError::SourceUnavailable(source_path.clone()))?;
    let parsed = parse_file_by_format(&source_path, file.format)?;
    if std::fs::read(&source_path).map_err(|_| ReconcileError::SourceUnavailable(source_path.clone()))? != source_bytes {
        return Err(ReconcileError::SourceChanged(source_path));
    }
    let source_digest = digest_of(&parsed);

    let request_json = serde_json::to_string(&CanonicalReconcileRequest {
        request_schema: RECONCILE_REQUEST_SCHEMA,
        kind: RECONCILE_OPERATION_KIND,
        actor_id: &request.actor_id,
        file_id: request.file_id,
        source_sha256: &source_digest,
    })?;
    let request_sha256 = sha256(&request_json);

    let mut conn = db.get()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let repo = OperationRepository::new(&tx);

    // Replay by id, before any live-state read.
    if let Some(stored) = repo.find_operation(request.operation_id)? {
        if stored.request_json != request_json {
            return Err(ReconcileError::OperationIdReused(request.operation_id));
        }
        let outcome: ApplyOutcome<ReconcileReceipt> = serde_json::from_str(&stored.outcome_json)?;
        commit.finish(tx)?;
        return match outcome {
            ApplyOutcome::Applied { value, .. } => Ok(value),
            _ => Err(ReconcileError::OperationIdReused(request.operation_id)),
        };
    }

    let plan = plan_reconciliation(&tx, &file, &parsed)?;
    let receipt = apply_plan(&tx, request, &file, &parsed, plan)?;

    // The operation row precedes its change rows: `operation_changes` carries
    // an immediate foreign key to `operations(id)`.
    let touched: Vec<Uuid> = receipt.changes.iter().map(|change| change.entity_id).collect();
    let scope = ProvenanceScope::project(file.project_id, touched);
    let outcome = ApplyOutcome::Applied {
        operation_id: request.operation_id,
        value: receipt.receipt.clone(),
    };
    insert_outcome(
        &tx,
        &repo,
        request.operation_id,
        &request.actor_id,
        RECONCILE_OPERATION_KIND,
        RECONCILE_REQUEST_SCHEMA,
        &request_sha256,
        &request_json,
        &outcome,
        &scope,
    )?;
    for (ordinal, change) in receipt.changes.iter().enumerate() {
        insert_reconcile_change(&tx, request.operation_id, ordinal as i64, change)?;
    }

    // The bytes just reconciled become the file's current source generation
    // in the same transaction: a changed file gets a new generation and the
    // old one is retained, an unchanged one adds no generation, and a file
    // imported before sources were recorded is adopted here. Staged bytes
    // are discarded if the transaction does not commit. A preview records
    // nothing: staging writes to the asset store, which a rolled-back
    // transaction does not undo.
    let store = crate::db::archive_store::AssetStore::for_database(db);
    let mut staged = crate::services::assets::StagedPaths::default();
    let finished = (|| -> Result<(), ReconcileError> {
        if !commit.is_preview() {
            crate::services::assets::record_file_source_in_tx(&tx, &store, &mut staged, file.id, &source_bytes)?;
        }
        if let Some(failpoint) = before_commit {
            failpoint()?;
        }
        Ok(())
    })();
    match finished {
        Ok(()) => {
            if let Err(error) = commit.finish(tx) {
                staged.discard(&store, &conn);
                return Err(error.into());
            }
        }
        Err(error) => {
            drop(tx);
            staged.discard(&store, &conn);
            return Err(error);
        }
    }
    Ok(receipt.receipt)
}

/// Refuse a DOCX reconciliation, naming the reason that is actually true.
///
/// The old refusal said reconciliation "does not exist yet". It exists now,
/// and a preserved DOCX still cannot use it — for a different and more
/// specific reason. A preserved DOCX's units are not identified by
/// [`ParsedSegment::id`] at all (the preserved parser sets it to `None`);
/// they are bound to the *current document epoch* by a part URI, a paragraph
/// path and a content-graph digest. Reimporting one is the registration of a
/// **new epoch** and the rebinding of every unit onto it, retiring the old
/// epoch through `services::assets::retire_current_epoch_in_tx`. This service
/// reconciles parsed units against stored segments; it neither registers nor
/// retires an epoch, and doing so silently would leave the file's asset
/// lineage claiming a document that is no longer on disk.
pub(crate) fn refuse_preserved_docx(db: &Database, file_id: Uuid) -> ReconcileError {
    use crate::services::docx_delivery::{
        docx_file_binding, DocxFileBinding, LEGACY_CONVERSION_ENTRY,
    };

    match docx_file_binding(db, file_id) {
        Ok(DocxFileBinding::Preserved { document_epoch, .. }) => ReconcileError::DocxEpoch(format!(
            "file {file_id} is a preserved DOCX at current epoch {document_epoch}; a second import \
             is a new document epoch, and source reconciliation neither registers nor retires one \
             — a preserved unit is identified by its part URI, paragraph path and content-graph \
             digest, not by a parsed unit id, so there is nothing here for this service to match on"
        )),
        Ok(DocxFileBinding::Legacy) => ReconcileError::DocxEpoch(format!(
            "file {file_id} is a legacy DOCX project; the legacy parser is not an import route any \
             more, run {LEGACY_CONVERSION_ENTRY} first"
        )),
        Ok(DocxFileBinding::Inconsistent { reason }) => ReconcileError::DocxInconsistent(reason),
        Err(error) => ReconcileError::DocxInconsistent(format!("{}: {error}", error.code())),
    }
}

/// A digest of what the parse actually produced, not of the file's bytes: a
/// reformatted file that yields identical units is the same reconciliation.
fn digest_of(parsed: &ParsedFile) -> String {
    let mut material = String::new();
    for segment in &parsed.segments {
        material.push_str(segment.id.as_deref().unwrap_or(""));
        material.push('\u{1}');
        material.push_str(&segment.source);
        material.push('\u{2}');
    }
    sha256(&material)
}

/// The file row and its project's directory.
fn load_file_and_project(
    db: &Database,
    file_id: Uuid,
) -> Result<(crate::models::ProjectFile, PathBuf), ReconcileError> {
    let repo = crate::db::ProjectRepository::new(db);
    let file = repo
        .get_file(&file_id)?
        .ok_or(ReconcileError::FileNotFound(file_id))?;
    let project = repo
        .get_project(&file.project_id)?
        .ok_or(ReconcileError::ProjectNotFound(file.project_id))?;
    Ok((file, PathBuf::from(&project.path)))
}

// ============================================================
// Planning (items 3, 4, 5)
// ============================================================

/// What reconciliation decided to do with one stored or incoming unit.
#[derive(Debug)]
enum Action {
    /// Matched, source identical. Only `idx` and the parser-owned metadata
    /// may move.
    Preserve {
        stored: Segment,
        incoming: usize,
        matched_by: MatchedBy,
    },
    /// Matched, source text changed. The target stays; the status is flagged.
    ChangedSource {
        stored: Segment,
        incoming: usize,
        matched_by: MatchedBy,
    },
    /// Nothing matched: a new unit.
    Add { incoming: usize },
    /// Nothing in the new source matched this stored segment.
    Remove { stored: Segment },
}

struct Plan {
    /// One entry per incoming unit, in the new file order, plus the removals.
    actions: Vec<Action>,
}

/// Load the stored segments and pair them with the incoming units.
fn plan_reconciliation(
    tx: &Transaction<'_>,
    file: &crate::models::ProjectFile,
    parsed: &ParsedFile,
) -> Result<Plan, ReconcileError> {
    let stored = load_segments_in_tx(tx, file.id)?;
    let pairs = match_units(file.format, parsed, &stored);

    let mut stored_by_id: HashMap<Uuid, Segment> =
        stored.into_iter().map(|s| (s.id, s)).collect();
    let mut actions = Vec::with_capacity(parsed.segments.len());
    let mut consumed: HashSet<Uuid> = HashSet::new();

    for (incoming, pairing) in pairs.iter().enumerate() {
        match pairing {
            Some((segment_id, matched_by)) => {
                let stored = stored_by_id
                    .remove(segment_id)
                    .expect("a stored segment is paired at most once");
                consumed.insert(*segment_id);
                if stored.source == parsed.segments[incoming].source {
                    actions.push(Action::Preserve {
                        stored,
                        incoming,
                        matched_by: *matched_by,
                    });
                } else {
                    actions.push(Action::ChangedSource {
                        stored,
                        incoming,
                        matched_by: *matched_by,
                    });
                }
            }
            None => actions.push(Action::Add { incoming }),
        }
    }
    let _ = consumed;

    // Whatever the new source did not claim has left it. Removals keep their
    // stored order so the ledger reads in file order.
    let mut leftovers: Vec<Segment> = stored_by_id.into_values().collect();
    leftovers.sort_by_key(|segment| segment.index);
    for stored in leftovers {
        actions.push(Action::Remove { stored });
    }

    Ok(Plan { actions })
}

/// The three matching passes. Returns, per incoming unit, the stored segment
/// it claims and how.
fn match_units(
    format: FileFormat,
    parsed: &ParsedFile,
    stored: &[Segment],
) -> Vec<Option<(Uuid, MatchedBy)>> {
    let mut result: Vec<Option<(Uuid, MatchedBy)>> = vec![None; parsed.segments.len()];
    let mut claimed: HashSet<Uuid> = HashSet::new();

    // --- Pass 1: the external id, when the format gives a name not a place.
    let use_ids = external_id_is_stable(format);
    let incoming_ids: Vec<Option<&str>> = parsed
        .segments
        .iter()
        .map(|segment| if use_ids { segment.id.as_deref() } else { None })
        .collect();
    let stored_ids: Vec<Option<&str>> = stored
        .iter()
        .map(|segment| {
            if use_ids {
                segment.metadata.original_id.as_deref()
            } else {
                None
            }
        })
        .collect();
    // An id that repeats on either side names nothing, so it is not used.
    let incoming_unique = unique_values(&incoming_ids);
    let stored_unique = unique_values(&stored_ids);
    let stored_by_external: HashMap<&str, Uuid> = stored
        .iter()
        .zip(&stored_ids)
        .filter_map(|(segment, id)| {
            id.filter(|id| stored_unique.contains(*id))
                .map(|id| (id, segment.id))
        })
        .collect();

    for (index, id) in incoming_ids.iter().enumerate() {
        let Some(id) = id.filter(|id| incoming_unique.contains(*id)) else {
            continue;
        };
        if let Some(segment_id) = stored_by_external.get(id) {
            if claimed.insert(*segment_id) {
                result[index] = Some((*segment_id, MatchedBy::ExternalId));
            }
        }
    }

    // --- Pass 2: exact source text, greedily in file order.
    let mut by_source: HashMap<&str, Vec<Uuid>> = HashMap::new();
    for segment in stored {
        if !claimed.contains(&segment.id) {
            by_source
                .entry(segment.source.as_str())
                .or_default()
                .push(segment.id);
        }
    }
    for (index, incoming) in parsed.segments.iter().enumerate() {
        if result[index].is_some() {
            continue;
        }
        if let Some(candidates) = by_source.get_mut(incoming.source.as_str()) {
            while let Some(candidate) = candidates.first().copied() {
                candidates.remove(0);
                if claimed.insert(candidate) {
                    result[index] = Some((candidate, MatchedBy::SourceText));
                    break;
                }
            }
        }
    }

    // --- Pass 3: position, and only between units neither side could name.
    //
    // A unit whose format *does* give a stable id, and whose id matched
    // nothing, is genuinely new. Pairing it positionally with a genuinely
    // removed unit would move one translation onto a different string, which
    // is the very failure this service exists to prevent.
    let nameless_incoming: Vec<usize> = (0..parsed.segments.len())
        .filter(|index| result[*index].is_none() && incoming_ids[*index].is_none())
        .collect();
    let nameless_stored: Vec<Uuid> = stored
        .iter()
        .zip(&stored_ids)
        .filter(|(segment, id)| !claimed.contains(&segment.id) && id.is_none())
        .map(|(segment, _)| segment.id)
        .collect();
    for (index, segment_id) in nameless_incoming.into_iter().zip(nameless_stored) {
        claimed.insert(segment_id);
        result[index] = Some((segment_id, MatchedBy::Position));
    }

    result
}

/// The values that appear exactly once.
fn unique_values<'a>(values: &[Option<&'a str>]) -> HashSet<&'a str> {
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for value in values.iter().flatten() {
        *seen.entry(*value).or_default() += 1;
    }
    seen.into_iter()
        .filter(|(_, count)| *count == 1)
        .map(|(value, _)| value)
        .collect()
}

// ============================================================
// Applying (items 3, 4, 5, 6)
// ============================================================

/// One row of the ledger: what a segment was, and what it became.
struct LedgerChange {
    entity_id: Uuid,
    before: Option<ReconciledSegment>,
    after: Option<ReconciledSegment>,
}

struct Applied {
    receipt: ReconcileReceipt,
    changes: Vec<LedgerChange>,
}

fn apply_plan(
    tx: &Transaction<'_>,
    request: &ReconcileRequest,
    file: &crate::models::ProjectFile,
    parsed: &ParsedFile,
    plan: Plan,
) -> Result<Applied, ReconcileError> {
    let mut changes = Vec::new();
    let mut matches = Vec::new();
    let (mut preserved, mut changed_source, mut added) = (0usize, 0usize, 0usize);
    let (mut removed_retained, mut removed_empty) = (0usize, 0usize);

    for action in plan.actions {
        match action {
            Action::Preserve {
                stored,
                incoming,
                matched_by,
            } => {
                let before = ReconciledSegment::from_segment(&stored);
                let after = preserved_row(&stored, &parsed.segments[incoming], incoming as i64);
                matches.push((stored.id, matched_by));
                preserved += 1;
                if !same_row(&before, &after)? {
                    update_segment_in_tx(tx, &after)?;
                    changes.push(LedgerChange {
                        entity_id: stored.id,
                        before: Some(before),
                        after: Some(after),
                    });
                }
            }
            Action::ChangedSource {
                stored,
                incoming,
                matched_by,
            } => {
                let before = ReconciledSegment::from_segment(&stored);
                let after = changed_source_row(&stored, &parsed.segments[incoming], incoming as i64);
                matches.push((stored.id, matched_by));
                changed_source += 1;
                update_segment_in_tx(tx, &after)?;
                changes.push(LedgerChange {
                    entity_id: stored.id,
                    before: Some(before),
                    after: Some(after),
                });
            }
            Action::Add { incoming } => {
                let segment = crate::parser::parsed_segment_to_model(
                    file.id,
                    file.project_id,
                    incoming as u32,
                    &parsed.segments[incoming],
                );
                let after = ReconciledSegment::from_segment(&segment);
                matches.push((segment.id, MatchedBy::New));
                added += 1;
                insert_segment_in_tx(tx, &after)?;
                changes.push(LedgerChange {
                    entity_id: segment.id,
                    before: None,
                    after: Some(after),
                });
            }
            Action::Remove { stored } => {
                let mut before = ReconciledSegment::from_segment(&stored);
                // Retention happens *before* the delete, because the delete
                // cascades the history away. `operation_changes` has no
                // foreign key to `segments`, so this record outlives the row.
                before.revisions = load_revisions_in_tx(tx, stored.id)?;
                if before.carries_work() {
                    removed_retained += 1;
                } else {
                    removed_empty += 1;
                }
                delete_segment_in_tx(tx, stored.id)?;
                changes.push(LedgerChange {
                    entity_id: stored.id,
                    before: Some(before),
                    after: None,
                });
            }
        }
    }

    refresh_file_row_in_tx(tx, file, parsed)?;

    Ok(Applied {
        receipt: ReconcileReceipt {
            operation_id: request.operation_id,
            file_id: file.id,
            filename: file.filename.clone(),
            source_lang: parsed.source_lang.clone(),
            target_lang: parsed.target_lang.clone(),
            segment_count: parsed.segments.len(),
            preserved,
            changed_source,
            added,
            removed_retained,
            removed_empty,
            matches,
            rows_changed: changes.len(),
        },
        changes,
    })
}

/// A unit whose source did not change: everything the translator owns stays,
/// and only what the file owns is refreshed.
///
/// `edit_revision` is deliberately **not** bumped. Nothing a client could be
/// holding a stale read of has changed; the unit moved in the file, that is
/// all. Its `segment_revisions` rows are untouched because the row is
/// updated, never deleted.
fn preserved_row(stored: &Segment, incoming: &ParsedSegment, idx: i64) -> ReconciledSegment {
    let mut row = ReconciledSegment::from_segment(stored);
    row.idx = idx;
    row.metadata = file_owned_metadata(&stored.metadata, incoming);
    // The raw speaker tag is evidence the file carries. A file that still
    // names a speaker restates it; a file that names none does not erase what
    // the project already knew.
    row.speaker_raw = incoming.speaker.clone().or_else(|| stored.speaker_raw.clone());
    row
}

/// A unit whose source text changed: the translation is kept and flagged.
fn changed_source_row(stored: &Segment, incoming: &ParsedSegment, idx: i64) -> ReconciledSegment {
    let mut row = preserved_row(stored, incoming, idx);
    let previous_source = stored.source.clone();
    row.source = incoming.source.clone();
    row.status = CHANGED_SOURCE_STATUS;
    // Never silently: the note carries the source the target was written
    // against, so the translator can see what moved without diffing files.
    let mut note = SegmentNote::new(
        format!("source changed on reimport; previously: {previous_source}"),
        NoteType::Warning,
    );
    note.author = Some(format!("service:{RECONCILE_OPERATION_KIND}"));
    row.notes.push(note);
    // The row a client may be holding is now stale in the way that matters.
    row.revision = stored.revision.saturating_add(1);
    row
}

/// The metadata fields the *file* owns, refreshed from the incoming unit; the
/// rest of `SegmentMetadata` is left as the project has it.
fn file_owned_metadata(stored: &SegmentMetadata, incoming: &ParsedSegment) -> SegmentMetadata {
    let mut metadata = stored.clone();
    metadata.original_id = incoming.id.clone();
    metadata.resname = incoming.context.clone();
    metadata.max_length = incoming.max_length;
    metadata.state_qualifier = incoming.state.clone();
    metadata.properties = incoming.properties.clone();
    // Preserve project/translator-owned `housecat:*` annotations (LQA issues,
    // context cues, sync baselines) across source file reconciliation.
    for (k, v) in &stored.properties {
        if k.starts_with("housecat:") {
            metadata.properties.entry(k.clone()).or_insert_with(|| v.clone());
        }
    }
    if let Some(state) = &incoming.state {
        metadata
            .properties
            .insert("state".to_string(), state.clone());
    }
    metadata
}

// ============================================================
// Transaction-scoped storage
// ============================================================

fn load_segments_in_tx(tx: &Transaction<'_>, file_id: Uuid) -> Result<Vec<Segment>, ReconcileError> {
    let mut stmt = tx.prepare("SELECT * FROM segments WHERE file_id = ? ORDER BY idx")?;
    let segments = stmt
        .query_map([file_id.to_string()], SegmentRepository::row_to_segment)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(segments)
}

fn load_revisions_in_tx(
    tx: &Transaction<'_>,
    segment_id: Uuid,
) -> Result<Vec<RetainedRevision>, ReconcileError> {
    let mut stmt = tx.prepare(
        "SELECT id, version, target_text, target_present, source_type, character_card_id,
                prompt_id, notes, created_at, created_by, operation_id, edit_revision
         FROM segment_revisions WHERE segment_id = ? ORDER BY version",
    )?;
    let rows = stmt
        .query_map([segment_id.to_string()], |row| {
            Ok(RetainedRevision {
                id: Uuid::parse_str(&row.get::<_, String>(0)?).unwrap_or_else(|_| Uuid::nil()),
                version: row.get(1)?,
                target_text: row.get(2)?,
                target_present: row.get::<_, i64>(3)? != 0,
                source_type: row.get(4)?,
                character_card_id: row.get(5)?,
                prompt_id: row.get(6)?,
                notes: row.get(7)?,
                created_at: row.get(8)?,
                created_by: row.get(9)?,
                operation_id: row.get(10)?,
                edit_revision: row.get(11)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Update a segment **in place**. The row is never deleted and reinserted, so
/// `segment_revisions`' cascade never fires for a segment that survives.
fn update_segment_in_tx(
    tx: &Transaction<'_>,
    row: &ReconciledSegment,
) -> Result<(), ReconcileError> {
    tx.execute(
        r#"
        UPDATE segments SET
            idx = ?, source = ?, target = ?, target_present = ?, status = ?, locked = ?,
            staged = ?, match_info = ?, notes = ?, metadata = ?,
            modified_at = strftime('%Y-%m-%dT%H:%M:%SZ','now'),
            speaker_raw = ?, speaker_id = ?, speaker_source = ?, phase_id = ?, phase_source = ?,
            edit_revision = ?
        WHERE id = ?
        "#,
        params![
            row.idx,
            row.source,
            row.target,
            row.target_present,
            status_to_db(row.status),
            row.locked,
            row.staged,
            optional_json(&row.match_info)?,
            serde_json::to_string(&row.notes)?,
            serde_json::to_string(&row.metadata)?,
            row.speaker_raw,
            row.speaker_id.map(|id| id.to_string()),
            row.speaker_source.map(|source| source.as_str()),
            row.phase_id.map(|id| id.to_string()),
            row.phase_source.map(|source| source.as_str()),
            row.revision,
            row.segment_id.to_string(),
        ],
    )?;
    Ok(())
}

fn insert_segment_in_tx(
    tx: &Transaction<'_>,
    row: &ReconciledSegment,
) -> Result<(), ReconcileError> {
    tx.execute(
        r#"
        INSERT INTO segments
        (id, file_id, project_id, idx, source, target, target_present, status, locked, staged,
         match_info, notes, metadata, created_at, modified_at, modified_by,
         speaker_raw, speaker_id, speaker_source, phase_id, phase_source, edit_revision)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?,
                strftime('%Y-%m-%dT%H:%M:%SZ','now'),
                strftime('%Y-%m-%dT%H:%M:%SZ','now'), NULL, ?, ?, ?, ?, ?, ?)
        "#,
        params![
            row.segment_id.to_string(),
            row.file_id.to_string(),
            row.project_id.to_string(),
            row.idx,
            row.source,
            row.target,
            row.target_present,
            status_to_db(row.status),
            row.locked,
            row.staged,
            optional_json(&row.match_info)?,
            serde_json::to_string(&row.notes)?,
            serde_json::to_string(&row.metadata)?,
            row.speaker_raw,
            row.speaker_id.map(|id| id.to_string()),
            row.speaker_source.map(|source| source.as_str()),
            row.phase_id.map(|id| id.to_string()),
            row.phase_source.map(|source| source.as_str()),
            row.revision,
        ],
    )?;
    Ok(())
}

fn delete_segment_in_tx(tx: &Transaction<'_>, segment_id: Uuid) -> Result<(), ReconcileError> {
    tx.execute("DELETE FROM segments WHERE id = ?", [segment_id.to_string()])?;
    Ok(())
}

/// The file's own row: the metadata the parse recovered (export templates
/// among it) and its recounted statistics.
fn refresh_file_row_in_tx(
    tx: &Transaction<'_>,
    file: &crate::models::ProjectFile,
    parsed: &ParsedFile,
) -> Result<(), ReconcileError> {
    let total: i64 = tx.query_row(
        "SELECT COUNT(*) FROM segments WHERE file_id = ?",
        [file.id.to_string()],
        |row| row.get(0),
    )?;
    let translated: i64 = tx.query_row(
        "SELECT COUNT(*) FROM segments WHERE file_id = ? AND target_present = 1",
        [file.id.to_string()],
        |row| row.get(0),
    )?;
    let stats = crate::models::FileStats {
        total_segments: total as u32,
        translated_segments: translated as u32,
        total_words: file.stats.total_words,
        translated_words: file.stats.translated_words,
    };
    // Preserve HouseCat-owned linkage metadata (such as agency package provenance
    // and Byron kit bindings) across source reconciliation so reimported files
    // remain attached to their return package or kit.
    let mut merged_metadata = parsed.metadata.properties.clone();
    for (k, v) in &file.metadata {
        if k.starts_with("housecat:agency_package_") || k.starts_with("byron_") {
            merged_metadata.entry(k.clone()).or_insert_with(|| v.clone());
        }
    }
    tx.execute(
        "UPDATE project_files SET metadata = ?, stats = ?,
         modified_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = ?",
        params![
            serde_json::to_string(&merged_metadata)?,
            serde_json::to_string(&stats)?,
            file.id.to_string(),
        ],
    )?;
    Ok(())
}

/// One `operation_changes` row. `before_json` is null for an addition and
/// `after_json` is null for a removal, which is how a reader tells the two
/// apart without consulting the segments table — which, for a removal, no
/// longer has anything to say.
fn insert_reconcile_change(
    tx: &Transaction<'_>,
    operation_id: OperationId,
    ordinal: i64,
    change: &LedgerChange,
) -> Result<(), ReconcileError> {
    tx.execute(
        "INSERT INTO operation_changes
         (operation_id, ordinal, entity_kind, entity_id, before_revision, after_revision,
          before_json, after_json)
         VALUES (?, ?, 'segment', ?, ?, ?, ?, ?)",
        params![
            operation_id.0.to_string(),
            ordinal,
            change.entity_id.to_string(),
            change.before.as_ref().map(|row| row.revision),
            change.after.as_ref().map(|row| row.revision),
            optional_json(&change.before)?,
            optional_json(&change.after)?,
        ],
    )?;
    Ok(())
}

/// Whether two records describe the same stored row, compared on their
/// canonical bytes because `SegmentMetadata` and friends are not `Eq`.
fn same_row(left: &ReconciledSegment, right: &ReconciledSegment) -> Result<bool, serde_json::Error> {
    Ok(serde_json::to_vec(left)? == serde_json::to_vec(right)?)
}

fn optional_json<T: Serialize>(value: &Option<T>) -> Result<Option<String>, serde_json::Error> {
    value.as_ref().map(serde_json::to_string).transpose()
}

/// Read every retained removal from a reconciliation, newest ledger row
/// first. This is the recovery story for item 5: a later slice reinserts from
/// these records, which survive because `operation_changes` has no foreign
/// key to `segments`.
pub fn retained_removals(
    db: &Database,
    operation_id: OperationId,
) -> Result<Vec<ReconciledSegment>, ReconcileError> {
    let conn = db.get()?;
    let mut stmt = conn.prepare(
        "SELECT before_json FROM operation_changes
         WHERE operation_id = ? AND after_json IS NULL AND before_json IS NOT NULL
         ORDER BY ordinal",
    )?;
    let rows = stmt
        .query_map([operation_id.0.to_string()], |row| row.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    rows.iter()
        .map(|json| serde_json::from_str(json).map_err(ReconcileError::from))
        .collect()
}

/// The reconciliation operations recorded against a file, oldest first.
pub fn reconciliations_for_file(
    db: &Database,
    file_id: Uuid,
) -> Result<Vec<OperationId>, ReconcileError> {
    let conn = db.get()?;
    let mut stmt = conn.prepare(
        "SELECT id, request_json FROM operations WHERE kind = ? ORDER BY committed_at, id",
    )?;
    let rows = stmt
        .query_map([RECONCILE_OPERATION_KIND], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let wanted = file_id.to_string();
    Ok(rows
        .into_iter()
        .filter(|(_, request)| {
            serde_json::from_str::<serde_json::Value>(request)
                .ok()
                .and_then(|value| {
                    value
                        .get("file_id")
                        .and_then(serde_json::Value::as_str)
                        .map(|id| id == wanted)
                })
                .unwrap_or(false)
        })
        .filter_map(|(id, _)| Uuid::parse_str(&id).ok().map(OperationId))
        .collect())
}

/// The path a reconciliation reads, for adapters that want to report it.
pub fn source_path_for_file(db: &Database, file_id: Uuid) -> Result<PathBuf, ReconcileError> {
    let (file, project_path) = load_file_and_project(db, file_id)?;
    Ok(project_path.join(Path::new(&file.relative_path)))
}

// ============================================================
// Restoring what a reconciliation set aside
// ============================================================

/// The operation kind written to the ledger when set-aside segments are
/// put back.
pub const RESTORE_OPERATION_KIND: &str = "restore_removed_segments";

/// Schema tag for the canonical restore request.
pub const RESTORE_REQUEST_SCHEMA: i64 = 1;

/// A worked segment that a reconciliation removed from a file and that is
/// not in the project now: what the translator can restore.
#[derive(Debug, Clone, Serialize)]
pub struct SetAsideSegment {
    /// The reconciliation that removed it.
    pub removed_by: OperationId,
    /// When that reconciliation was committed.
    pub removed_at: String,
    /// The complete record, as it was the moment before it was removed.
    pub segment: ReconciledSegment,
}

/// What [`restore_removed_segments`] did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestoreReceipt {
    pub operation_id: OperationId,
    pub file_id: Uuid,
    /// Segments put back, in the order they were appended to the file.
    pub restored: Vec<Uuid>,
    /// Requested segments that are already in the project. Nothing was done
    /// to them, so a repeated call is a no-op.
    pub already_present: Vec<Uuid>,
    /// Whether anything was written.
    pub changed: bool,
}

/// The worked segments reconciliations have removed from `file_id` that are
/// not in the project now, newest removal first.
///
/// A segment that was removed, restored and removed again appears once, with
/// its most recent record.
pub fn set_aside_segments(db: &Database, file_id: Uuid) -> Result<Vec<SetAsideSegment>, ReconcileError> {
    let conn = db.get()?;
    set_aside_in(&conn, file_id)
}

fn set_aside_in(
    conn: &rusqlite::Connection,
    file_id: Uuid,
) -> Result<Vec<SetAsideSegment>, ReconcileError> {
    let mut stmt = conn.prepare(
        "SELECT c.operation_id, o.committed_at, c.before_json
         FROM operation_changes c
         JOIN operations o ON o.id = c.operation_id
         WHERE o.kind = ?1 AND c.entity_kind = 'segment'
           AND c.after_json IS NULL AND c.before_json IS NOT NULL
           AND NOT EXISTS (SELECT 1 FROM segments s WHERE s.id = c.entity_id)
         ORDER BY o.committed_at DESC, o.rowid DESC, c.ordinal",
    )?;
    let rows = stmt
        .query_map([RECONCILE_OPERATION_KIND], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut seen = HashSet::new();
    let mut set_aside = Vec::new();
    for (operation_id, removed_at, before_json) in rows {
        let segment: ReconciledSegment = serde_json::from_str(&before_json)?;
        if segment.file_id != file_id || !seen.insert(segment.segment_id) {
            continue;
        }
        let Ok(operation_id) = Uuid::parse_str(&operation_id) else {
            continue;
        };
        set_aside.push(SetAsideSegment {
            removed_by: OperationId(operation_id),
            removed_at,
            segment,
        });
    }
    Ok(set_aside)
}

#[derive(Serialize)]
struct CanonicalRestoreRequest<'a> {
    request_schema: i64,
    kind: &'static str,
    actor_id: &'a ActorId,
    file_id: Uuid,
    segment_ids: &'a [Uuid],
}

/// Put back worked segments a reconciliation removed from `file_id`.
///
/// `segment_ids` names the ones to restore; `None` restores every segment
/// [`set_aside_segments`] lists. Each comes back with the id it had, its
/// target and presence exactly, status, lock, notes, match, speaker, phase,
/// metadata, edit revision and its whole revision history. Its place in the
/// source is gone (the source no longer contains it), so it is appended to
/// the end of the file. A later reimport of a source that still lacks it sets
/// it aside again; nothing is lost by that either.
///
/// One transaction and one ledger operation. A segment that is already in
/// the project is reported in `already_present` and left alone, so calling
/// this twice changes nothing the second time. A requested id that was never
/// set aside from this file is an error and nothing is written.
pub fn restore_removed_segments(
    db: &Database,
    file_id: Uuid,
    segment_ids: Option<&[Uuid]>,
    actor: &ActorId,
) -> Result<RestoreReceipt, ReconcileError> {
    let (file, _) = load_file_and_project(db, file_id)?;
    let operation_id = OperationId(Uuid::new_v4());

    let mut conn = db.get()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let available = set_aside_in(&tx, file_id)?;

    let mut already_present = Vec::new();
    let chosen: Vec<&SetAsideSegment> = match segment_ids {
        None => available.iter().collect(),
        Some(ids) => {
            let mut chosen = Vec::new();
            for id in ids {
                if let Some(found) = available.iter().find(|entry| entry.segment.segment_id == *id) {
                    if !chosen.iter().any(|entry: &&SetAsideSegment| entry.segment.segment_id == *id) {
                        chosen.push(found);
                    }
                    continue;
                }
                let exists: bool = tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM segments WHERE id = ?1 AND file_id = ?2)",
                    params![id.to_string(), file_id.to_string()],
                    |row| row.get(0),
                )?;
                if exists {
                    already_present.push(*id);
                } else {
                    return Err(ReconcileError::NotSetAside { segment_id: *id, file_id });
                }
            }
            chosen
        }
    };

    if chosen.is_empty() {
        tx.commit()?;
        return Ok(RestoreReceipt {
            operation_id,
            file_id,
            restored: Vec::new(),
            already_present,
            changed: false,
        });
    }

    let mut next_idx: i64 = tx.query_row(
        "SELECT COALESCE(MAX(idx), -1) + 1 FROM segments WHERE file_id = ?1",
        [file_id.to_string()],
        |row| row.get(0),
    )?;
    let mut restored = Vec::new();
    let mut changes = Vec::new();
    for entry in chosen {
        let mut row = entry.segment.clone();
        row.idx = next_idx;
        next_idx += 1;
        insert_segment_in_tx(&tx, &row)?;
        for revision in &row.revisions {
            // A card or prompt deleted since the removal cannot be pointed at
            // again; the revision text is what must come back.
            tx.execute(
                "INSERT INTO segment_revisions
                 (id, segment_id, version, target_text, target_present, source_type,
                  character_card_id, prompt_id, notes, created_at, created_by, operation_id,
                  edit_revision)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6,
                         (SELECT id FROM character_cards WHERE id = ?7),
                         (SELECT id FROM translation_prompts WHERE id = ?8),
                         ?9, ?10, ?11, ?12, ?13)",
                params![
                    revision.id.to_string(),
                    row.segment_id.to_string(),
                    revision.version,
                    revision.target_text,
                    revision.target_present,
                    revision.source_type,
                    revision.character_card_id,
                    revision.prompt_id,
                    revision.notes,
                    revision.created_at,
                    revision.created_by,
                    revision.operation_id,
                    revision.edit_revision,
                ],
            )?;
        }
        restored.push(row.segment_id);
        changes.push(LedgerChange {
            entity_id: row.segment_id,
            before: None,
            after: Some(row),
        });
    }

    // The file's counts, without touching its stored metadata.
    let total: i64 = tx.query_row(
        "SELECT COUNT(*) FROM segments WHERE file_id = ?1",
        [file_id.to_string()],
        |row| row.get(0),
    )?;
    let translated: i64 = tx.query_row(
        "SELECT COUNT(*) FROM segments WHERE file_id = ?1 AND target_present = 1",
        [file_id.to_string()],
        |row| row.get(0),
    )?;
    let stats = crate::models::FileStats {
        total_segments: total as u32,
        translated_segments: translated as u32,
        total_words: file.stats.total_words,
        translated_words: file.stats.translated_words,
    };
    tx.execute(
        "UPDATE project_files SET stats = ?1,
         modified_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = ?2",
        params![serde_json::to_string(&stats)?, file_id.to_string()],
    )?;

    let receipt = RestoreReceipt {
        operation_id,
        file_id,
        restored: restored.clone(),
        already_present,
        changed: true,
    };
    let request_json = serde_json::to_string(&CanonicalRestoreRequest {
        request_schema: RESTORE_REQUEST_SCHEMA,
        kind: RESTORE_OPERATION_KIND,
        actor_id: actor,
        file_id,
        segment_ids: &restored,
    })?;
    let repo = OperationRepository::new(&tx);
    insert_outcome(
        &tx,
        &repo,
        operation_id,
        actor,
        RESTORE_OPERATION_KIND,
        RESTORE_REQUEST_SCHEMA,
        &sha256(&request_json),
        &request_json,
        &ApplyOutcome::Applied {
            operation_id,
            value: receipt.clone(),
        },
        &ProvenanceScope::project(file.project_id, restored),
    )?;
    for (ordinal, change) in changes.iter().enumerate() {
        insert_reconcile_change(&tx, operation_id, ordinal as i64, change)?;
    }
    tx.commit()?;
    Ok(receipt)
}

#[cfg(test)]
#[path = "reconcile_tests.rs"]
mod tests;
