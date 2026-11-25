//! Preserved DOCX delivery (packet L07-03): import with a registered
//! preserved epoch and unit bindings, complete-file export through the
//! accepted target engine under a lease, legacy detection and the explicit,
//! verified legacy conversion.
//!
//! Contracts: `docs/implementation/attack/docx-target-graph-proposal.md`,
//! `l07-docx-contract.md`, `archive-successor-contract-proposal.md`
//! (preserved documents) and the unit-binding property of
//! `preserved-backup-contract-proposal.md`.
//!
//! Authority rules this module keeps:
//!
//! - The `preserved_documents` row is the only evidence that a file is a
//!   preserved DOCX; a file without one is legacy. Nothing is sniffed from
//!   bytes or target strings.
//! - Presence comes from the database pair `(target, target_present)` and is
//!   never derived from text emptiness.
//! - The export lease is a held IMMEDIATE transaction: no target edit, epoch
//!   replacement or file deletion can commit between the snapshot and the
//!   atomic publish.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::Serialize;
use uuid::Uuid;

use crate::db::archive_store::{
    ArchiveStoreError, AssetKind, AssetRole, AssetStore, AssetVersionRepository, DocumentEpoch,
    DocxRetainedManifestVerifier, PreservedDocumentRepository, PreservedDocumentRow,
    DOCX_PRESERVED_V1,
};
use crate::db::{Database, DbError, SegmentRepository};
use crate::models::{FileFormat, Segment};
use crate::parser::docx::{
    author_docx_display_target_v1, author_docx_plain_target_v1, author_docx_target_v1, prepare_docx_export_v1,
    publish_docx_export_v1, render_docx_export_v1, verify_docx_target_coverage_v1,
    DocxArchiveLimits, DocxExportLease, DocxParagraphItemV1, DocxParser,
    DocxPlainTextPlacementV1, DocxPreservedDocument, DocxSegmentTargetSnapshotV1,
    DocxTargetAuthoringContextV1, DocxTargetCodecLimitsV1, DocxTargetError, DocxTargetIntentV1,
    VerifiedDocxTargetSkeletonSetV1,
};
pub use crate::parser::docx::{DecodedDocxUnitBindingV1, DOCX_UNIT_BINDING_KEY};
use crate::parser::{parsed_segment_to_model, ParserError};
use crate::services::assets::{
    record_file_source_in_tx,
    register_preserved_original_in_tx, PreservedOriginalRequest, StagedPaths,
};

#[cfg(test)]
#[path = "docx_delivery_tests.rs"]
mod tests;

/// The name adapters must surface when a legacy project needs conversion.
pub const LEGACY_CONVERSION_ENTRY: &str = "convert_legacy_docx_project";

/// Marker in the name of an export staging file beside its destination.
const EXPORT_STAGING_MARKER: &str = ".housecat-export-";
const EXPORT_STAGING_SUFFIX: &str = ".tmp";
/// A staging file older than this at the start of an export is an orphan of
/// a crashed process, not a concurrent export in flight.
const STALE_STAGING_AGE: Duration = Duration::from_secs(10 * 60);

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, thiserror::Error)]
pub enum DocxDeliveryError {
    #[error(transparent)]
    Database(#[from] DbError),
    #[error("database operation failed: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error(transparent)]
    Archive(#[from] ArchiveStoreError),
    #[error(transparent)]
    Parser(#[from] ParserError),
    #[error(transparent)]
    Engine(#[from] DocxTargetError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("serialization failed: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("project {0} not found")]
    ProjectNotFound(Uuid),
    #[error("file {0} not found")]
    FileNotFound(Uuid),
    #[error("file {file_id} is {format:?}, not a DOCX")]
    NotDocx { file_id: Uuid, format: FileFormat },
    #[error(
        "file {file_id} is a legacy DOCX project with no preserved epoch; run {conversion_entry} first"
    )]
    LegacyProject {
        file_id: Uuid,
        conversion_entry: &'static str,
    },
    #[error("file {file_id} is already imported at this path (current epoch {document_epoch:?}); reimport is a separate, explicit path")]
    AlreadyImported {
        file_id: Uuid,
        document_epoch: Option<Uuid>,
    },
    #[error("file {file_id} already has current preserved epoch {document_epoch}")]
    AlreadyPreserved { file_id: Uuid, document_epoch: Uuid },
    #[error("the original DOCX bytes for file {file_id} are unavailable at {path}")]
    OriginalUnavailable { file_id: Uuid, path: PathBuf },
    #[error("segment {segment_id} carries a malformed DOCX unit binding: {reason}")]
    MalformedBinding { segment_id: Uuid, reason: String },
    #[error("file {file_id} is in an inconsistent preserved state: {reason}")]
    Inconsistent { file_id: Uuid, reason: String },
    #[error("segment {segment_id} is at revision {actual}, export expected {expected}")]
    StaleSegmentRevision {
        segment_id: Uuid,
        expected: i64,
        actual: i64,
    },
    #[error("{0}")]
    Validation(String),
}

impl DocxDeliveryError {
    /// Machine-readable code for adapters.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Database(_) | Self::Sqlite(_) => "database",
            Self::Archive(_) => "archive_store",
            Self::Parser(_) => "parser",
            Self::Engine(error) => engine_code(error),
            Self::Io(_) => "io",
            Self::Serialization(_) => "serialization",
            Self::ProjectNotFound(_) => "project_not_found",
            Self::FileNotFound(_) => "file_not_found",
            Self::NotDocx { .. } => "not_docx",
            Self::LegacyProject { .. } => "legacy_project",
            Self::AlreadyImported { .. } => "already_imported",
            Self::AlreadyPreserved { .. } => "already_preserved",
            Self::OriginalUnavailable { .. } => "original_unavailable",
            Self::MalformedBinding { .. } => "malformed_binding",
            Self::Inconsistent { .. } => "inconsistent",
            Self::StaleSegmentRevision { .. } => "stale_segment_revision",
            Self::Validation(_) => "validation",
        }
    }
}

fn engine_code(error: &DocxTargetError) -> &'static str {
    match error {
        DocxTargetError::MalformedTargetGraph(_) => "malformed_target_graph",
        DocxTargetError::NonCanonicalTargetGraph => "noncanonical_target_graph",
        DocxTargetError::InvalidXmlCharacter => "invalid_xml_character",
        DocxTargetError::TargetLimitExceeded(_) => "target_limit_exceeded",
        DocxTargetError::UnknownReference(_) => "unknown_reference",
        DocxTargetError::ReferenceKindMismatch(_) => "reference_kind_mismatch",
        DocxTargetError::DuplicateReference(_) => "duplicate_reference",
        DocxTargetError::MissingReference(_) => "missing_reference",
        DocxTargetError::InvalidContainerParent(_) => "invalid_container_parent",
        DocxTargetError::UnbalancedContainer => "unbalanced_container",
        DocxTargetError::UnbalancedAnchorPair => "unbalanced_anchor_pair",
        DocxTargetError::UnsupportedAnchorTopology(_) => "unsupported_anchor_topology",
        DocxTargetError::UnsupportedFixedOccurrenceTopology(_) => {
            "unsupported_fixed_occurrence_topology"
        }
        DocxTargetError::UnsupportedMovement(_) => "unsupported_movement",
        DocxTargetError::UnsupportedPointCodeCarrier(_) => "unsupported_point_code_carrier",
        DocxTargetError::UnsupportedVisibleOpaque(_) => "unsupported_visible_opaque",
        DocxTargetError::NamespaceClosureConflict(_) => "namespace_closure_conflict",
        DocxTargetError::AmbiguousTextPlacement => "ambiguous_text_placement",
        DocxTargetError::LegacyOriginalUnavailable => "legacy_original_unavailable",
        DocxTargetError::LegacySourceReconciliationFailed => {
            "legacy_source_reconciliation_failed"
        }
        DocxTargetError::LegacyPlacementRequired => "legacy_placement_required",
        DocxTargetError::SourceCoverageMismatch(_) => "source_coverage_mismatch",
        DocxTargetError::TargetCoverageMismatch(_) => "target_coverage_mismatch",
        DocxTargetError::WrongFile => "wrong_file",
        DocxTargetError::WrongUnit => "wrong_unit",
        DocxTargetError::StaleDocumentEpoch => "stale_document_epoch",
        DocxTargetError::StaleSourceGraph => "stale_source_graph",
        DocxTargetError::StaleTargetSkeleton => "stale_target_skeleton",
        DocxTargetError::StaleSegmentRevision => "stale_segment_revision",
        DocxTargetError::OperationIdReused => "operation_id_reused",
        DocxTargetError::ExportLeaseLost => "export_lease_lost",
        DocxTargetError::OutputValidationFailed(_) => "output_validation_failed",
        DocxTargetError::Io(_) => "io",
    }
}

type Result<T> = std::result::Result<T, DocxDeliveryError>;

fn inconsistent(file_id: Uuid, reason: impl Into<String>) -> DocxDeliveryError {
    DocxDeliveryError::Inconsistent {
        file_id,
        reason: reason.into(),
    }
}

// ---------------------------------------------------------------------------
// Unit binding on a segment
// ---------------------------------------------------------------------------

/// The binding of a segment, if it carries one. A present but malformed
/// binding is an error, never "unbound".
pub fn segment_unit_binding(segment: &Segment) -> Result<Option<DecodedDocxUnitBindingV1>> {
    match segment.metadata.properties.get(DOCX_UNIT_BINDING_KEY) {
        None => Ok(None),
        Some(json) => DecodedDocxUnitBindingV1::decode(json)
            .map(Some)
            .map_err(|error| DocxDeliveryError::MalformedBinding {
                segment_id: segment.id,
                reason: error.to_string(),
            }),
    }
}

impl DecodedDocxUnitBindingV1 {
    /// See [`segment_unit_binding`].
    pub fn from_segment(segment: &Segment) -> Result<Option<Self>> {
        segment_unit_binding(segment)
    }
}

// ---------------------------------------------------------------------------
// Row access on one connection (so the export lease sees one snapshot)
// ---------------------------------------------------------------------------

struct FileRow {
    id: Uuid,
    project_id: Uuid,
    format: FileFormat,
    relative_path: PathBuf,
    project_path: PathBuf,
}

fn load_file(conn: &Connection, file_id: Uuid) -> Result<FileRow> {
    let row = conn
        .query_row(
            "SELECT f.project_id, f.format, f.relative_path, p.path
             FROM project_files f JOIN projects p ON p.id = f.project_id
             WHERE f.id = ?",
            [file_id.to_string()],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            },
        )
        .optional()?
        .ok_or(DocxDeliveryError::FileNotFound(file_id))?;
    let project_id = Uuid::parse_str(&row.0)
        .map_err(|_| inconsistent(file_id, "project_files.project_id is not a UUID"))?;
    Ok(FileRow {
        id: file_id,
        project_id,
        format: FileFormat::from_id(&row.1),
        relative_path: PathBuf::from(row.2),
        project_path: PathBuf::from(row.3),
    })
}

fn require_docx(file: &FileRow) -> Result<()> {
    if file.format != FileFormat::Docx {
        return Err(DocxDeliveryError::NotDocx {
            file_id: file.id,
            format: file.format,
        });
    }
    Ok(())
}

fn load_segments(conn: &Connection, file_id: Uuid) -> Result<Vec<Segment>> {
    let mut statement = conn.prepare("SELECT * FROM segments WHERE file_id = ? ORDER BY idx")?;
    let rows = statement
        .query_map([file_id.to_string()], SegmentRepository::row_to_segment)?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

// ---------------------------------------------------------------------------
// Legacy detection
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DocxFileBinding {
    /// The file has a current preserved epoch and every segment is bound.
    Preserved {
        document_epoch: Uuid,
        record_id: Uuid,
    },
    /// No preserved row and no bound segment: a project imported before
    /// preserved delivery landed.
    Legacy,
    /// No preserved row but at least one bound segment, or a preserved row
    /// with an unbound segment.
    Inconsistent { reason: String },
}

fn classify(
    file_id: Uuid,
    preserved: Option<&PreservedDocumentRow>,
    segments: &[Segment],
) -> Result<DocxFileBinding> {
    let mut bound = 0usize;
    for segment in segments {
        if segment_unit_binding(segment)?.is_some() {
            bound += 1;
        }
    }
    let total = segments.len();
    Ok(match preserved {
        Some(row) if bound == total => match row.document_epoch {
            DocumentEpoch::Uuid(document_epoch) => DocxFileBinding::Preserved {
                document_epoch,
                record_id: row.record_id,
            },
            DocumentEpoch::Revision(_) => DocxFileBinding::Inconsistent {
                reason: format!(
                    "file {file_id}: a {DOCX_PRESERVED_V1} epoch must be a UUID, not a revision"
                ),
            },
        },
        Some(_) => DocxFileBinding::Inconsistent {
            reason: format!(
                "file {file_id} has a current preserved epoch but {} of {total} segments are unbound",
                total - bound
            ),
        },
        None if bound == 0 => DocxFileBinding::Legacy,
        None => DocxFileBinding::Inconsistent {
            reason: format!(
                "file {file_id} has no preserved epoch but {bound} of {total} segments carry a unit binding"
            ),
        },
    })
}

/// Classify a DOCX file from its rows alone.
pub fn docx_file_binding(db: &Database, file_id: Uuid) -> Result<DocxFileBinding> {
    let conn = db.get()?;
    let file = load_file(&conn, file_id)?;
    require_docx(&file)?;
    let segments = load_segments(&conn, file_id)?;
    let preserved = PreservedDocumentRepository::new(&conn).current_for_file(file_id)?;
    classify(file_id, preserved.as_ref(), &segments)
}

// ---------------------------------------------------------------------------
// Import
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DocxImportReceipt {
    pub file_id: Uuid,
    pub project_id: Uuid,
    pub record_id: Uuid,
    pub document_epoch: Uuid,
    pub package_sha256: String,
    pub unit_manifest_sha256: String,
    pub unit_count: usize,
    pub relative_path: PathBuf,
}

/// Where an imported file lives relative to its project: inside the project
/// directory it is referenced; outside, it is copied in (the same rule the
/// desktop import applies, so exports and checkpoints never touch the
/// translator's original).
fn stored_relative_path(project_path: &Path, source_path: &Path, filename: &str) -> Result<PathBuf> {
    let canonical_file = source_path
        .canonicalize()
        .unwrap_or_else(|_| source_path.to_path_buf());
    let canonical_project = project_path
        .canonicalize()
        .unwrap_or_else(|_| project_path.to_path_buf());
    match canonical_file.strip_prefix(&canonical_project) {
        Ok(relative) => Ok(relative.to_path_buf()),
        Err(_) => {
            std::fs::create_dir_all(project_path)?;
            std::fs::copy(&canonical_file, project_path.join(filename))?;
            Ok(PathBuf::from(filename))
        }
    }
}

fn existing_file_at(conn: &Connection, project_id: Uuid, relative_path: &Path) -> Result<Option<Uuid>> {
    let id: Option<String> = conn
        .query_row(
            "SELECT id FROM project_files WHERE project_id = ? AND relative_path = ?",
            params![
                project_id.to_string(),
                relative_path.to_string_lossy().to_string()
            ],
            |row| row.get(0),
        )
        .optional()?;
    id.map(|id| {
        Uuid::parse_str(&id)
            .map_err(|_| DocxDeliveryError::Validation("project_files.id is not a UUID".into()))
    })
    .transpose()
}

/// The `segments.status` spelling (the repository's private mapping).
fn status_str(status: crate::models::SegmentStatus) -> &'static str {
    use crate::models::SegmentStatus;
    match status {
        SegmentStatus::Draft => "draft",
        SegmentStatus::Translated => "translated",
        SegmentStatus::Reviewed => "reviewed",
        SegmentStatus::Approved => "approved",
        SegmentStatus::Rejected => "rejected",
    }
}

fn insert_segment(conn: &Connection, segment: &Segment) -> Result<()> {
    let target_state = segment
        .target_state()
        .map_err(|error| DocxDeliveryError::Validation(error.to_string()))?;
    conn.execute(
        "INSERT INTO segments
         (id, file_id, project_id, idx, source, target, target_present, status, locked, staged,
          match_info, notes, metadata, created_at, modified_at, modified_by,
          speaker_raw, speaker_id, speaker_source, phase_id, phase_source, edit_revision)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        params![
            segment.id.to_string(),
            segment.file_id.to_string(),
            segment.project_id.to_string(),
            segment.index,
            segment.source,
            target_state.target(),
            target_state.is_present(),
            status_str(segment.status),
            segment.locked,
            segment.staged,
            segment
                .match_info
                .as_ref()
                .map(|m| serde_json::to_string(m).unwrap_or_default()),
            serde_json::to_string(&segment.notes)?,
            serde_json::to_string(&segment.metadata)?,
            segment.created_at.to_rfc3339(),
            segment.modified_at.to_rfc3339(),
            segment.modified_by,
            segment.speaker_raw,
            segment.speaker_id.map(|v| v.to_string()),
            segment.speaker_source.map(|v| v.as_str()),
            segment.phase_id.map(|v| v.to_string()),
            segment.phase_source.map(|v| v.as_str()),
            segment.revision,
        ],
    )?;
    Ok(())
}

/// Import a DOCX as a preserved file of `project_id`: parse it with the
/// preserved engine, register the original as the file's current epoch with
/// its verified source-binding manifest, and insert one absent segment per
/// manifest unit with its unit binding.
///
/// The file row, its segments and bindings, and the epoch commit in one
/// IMMEDIATE transaction through `register_preserved_original_in_tx`
/// (packet L00-02, item 3): a failure anywhere leaves zero rows and no
/// unreferenced staged bytes. There is no compensating delete.
pub fn import_docx_preserved(
    db: &Database,
    store: &AssetStore,
    project_id: Uuid,
    source_path: &Path,
) -> Result<DocxImportReceipt> {
    import_docx_preserved_with_failpoint(db, store, project_id, source_path, None)
}

/// Test seam: runs inside the import transaction after the segments are
/// written and before the epoch is registered.
pub(crate) fn import_docx_preserved_with_failpoint(
    db: &Database,
    store: &AssetStore,
    project_id: Uuid,
    source_path: &Path,
    after_segments: Option<FailPoint<'_>>,
) -> Result<DocxImportReceipt> {
    let project_path: String = db
        .get()?
        .query_row(
            "SELECT path FROM projects WHERE id = ?",
            [project_id.to_string()],
            |row| row.get(0),
        )
        .optional()?
        .ok_or(DocxDeliveryError::ProjectNotFound(project_id))?;
    let project_path = PathBuf::from(project_path);
    let bytes = std::fs::read(source_path)?;
    let document_epoch = Uuid::new_v4();
    let file_id = Uuid::new_v4();
    let import = DocxParser::new().parse_preserved_bytes(&bytes, document_epoch)?;
    let filename = source_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("unknown")
        .to_string();
    let relative_path = stored_relative_path(&project_path, source_path, &filename)?;

    {
        let conn = db.get()?;
        if let Some(existing) = existing_file_at(&conn, project_id, &relative_path)? {
            let epoch = PreservedDocumentRepository::new(&conn)
                .current_for_file(existing)?
                .and_then(|row| match row.document_epoch {
                    DocumentEpoch::Uuid(epoch) => Some(epoch),
                    DocumentEpoch::Revision(_) => None,
                });
            return Err(DocxDeliveryError::AlreadyImported {
                file_id: existing,
                document_epoch: epoch,
            });
        }
    }

    let manifest = DocxRetainedManifestVerifier::derive_manifest(&bytes, document_epoch)?;
    let segments: Vec<Segment> = import
        .file
        .segments
        .iter()
        .enumerate()
        .map(|(index, parsed)| parsed_segment_to_model(file_id, project_id, index as u32, parsed))
        .collect();
    let now = chrono::Utc::now();
    let stats = crate::models::FileStats {
        total_segments: segments.len() as u32,
        translated_segments: 0,
        total_words: 0,
        translated_words: 0,
    };

    // File, segments, bindings and the preserved epoch in one transaction.
    let mut conn = db.get()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut staged = StagedPaths::default();
    let registered = (|| -> Result<PreservedDocumentRow> {
        tx.execute(
            "INSERT INTO project_files
             (id, project_id, filename, format, relative_path, imported_at, modified_at, stats, metadata)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
            params![
                file_id.to_string(),
                project_id.to_string(),
                filename,
                FileFormat::Docx.as_str(),
                relative_path.to_string_lossy().to_string(),
                now.to_rfc3339(),
                now.to_rfc3339(),
                serde_json::to_string(&stats)?,
                serde_json::to_string(&import.file.metadata.properties)?,
            ],
        )?;
        for segment in &segments {
            insert_segment(&tx, segment)?;
        }
        if let Some(fail_point) = after_segments {
            fail_point()?;
        }
        // The package is also the file's ordinary source generation: every
        // project file has one, and a backup requires it of a DOCX as of
        // any other file. The preserved epoch below is the same bytes under
        // their own identity.
        record_file_source_in_tx(&tx, store, &mut staged, file_id, &bytes)?;
        Ok(register_preserved_original_in_tx(
            &tx,
            store,
            &mut staged,
            PreservedOriginalRequest {
                project_id,
                file_id,
                role: AssetRole::Current,
                format_profile: DOCX_PRESERVED_V1.into(),
                document_epoch: DocumentEpoch::Uuid(document_epoch),
                original_generation: document_epoch,
                original_bytes: bytes,
                source_binding_manifest: manifest,
            },
            &DocxRetainedManifestVerifier,
        )?)
    })();
    let record = match registered {
        Ok(record) => {
            tx.commit()?;
            record
        }
        Err(error) => {
            drop(tx);
            staged.discard(store, &conn);
            return Err(error);
        }
    };

    Ok(DocxImportReceipt {
        file_id,
        project_id,
        record_id: record.record_id,
        document_epoch,
        package_sha256: record.original_sha256,
        unit_manifest_sha256: record.unit_manifest_sha256,
        unit_count: segments.len(),
        relative_path,
    })
}

// ---------------------------------------------------------------------------
// Export
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxExportRequest<'a> {
    pub file_id: Uuid,
    pub destination: &'a Path,
    /// Optional optimistic guard: `(segment_id, revision)` pairs the caller
    /// displayed. A segment whose committed revision differs fails the export
    /// before anything is rendered. Empty means no guard.
    pub expected_revisions: &'a [(Uuid, i64)],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DocxExportWitness {
    pub segment_id: Uuid,
    pub segment_revision: i64,
    pub target_graph_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DocxExportReceipt {
    pub file_id: Uuid,
    pub project_id: Uuid,
    pub document_epoch: Uuid,
    pub source_package_sha256: String,
    pub output_package_sha256: String,
    pub byte_length: u64,
    pub changed_paragraph_count: usize,
    pub changed: bool,
    /// The preserved epoch's retained manifest digest: the source coverage
    /// the target coverage was verified against.
    pub unit_manifest_sha256: String,
    /// Ordered `(segment_id, revision, target_graph_sha256)` witnesses.
    pub witnesses: Vec<DocxExportWitness>,
    pub destination: PathBuf,
}

/// Export the translated package: lease, verify complete coverage from the
/// committed pairs, prepare, render to a temp beside the destination, and
/// publish atomically. Any failure leaves an existing destination untouched.
pub fn export_docx_preserved(
    db: &Database,
    store: &AssetStore,
    request: &DocxExportRequest<'_>,
) -> Result<DocxExportReceipt> {
    export_docx_preserved_with_failpoint(db, store, request, None)
}

/// Test seam: runs after rendering and before publication.
type FailPoint<'a> = &'a dyn Fn() -> Result<()>;

/// The immutable original of the current epoch, verified against the
/// catalog and the preserved row.
struct CurrentOriginal {
    row: PreservedDocumentRow,
    document_epoch: Uuid,
    document: DocxPreservedDocument,
    skeletons: VerifiedDocxTargetSkeletonSetV1,
}

fn load_current_original(
    conn: &Connection,
    store: &AssetStore,
    file: &FileRow,
    segments: &[Segment],
) -> Result<CurrentOriginal> {
    let preserved = PreservedDocumentRepository::new(conn).current_for_file(file.id)?;
    let (row, document_epoch) = match classify(file.id, preserved.as_ref(), segments)? {
        DocxFileBinding::Preserved { document_epoch, .. } => (
            preserved.expect("classified as preserved"),
            document_epoch,
        ),
        DocxFileBinding::Legacy => {
            return Err(DocxDeliveryError::LegacyProject {
                file_id: file.id,
                conversion_entry: LEGACY_CONVERSION_ENTRY,
            })
        }
        DocxFileBinding::Inconsistent { reason } => return Err(inconsistent(file.id, reason)),
    };
    if row.format_profile != DOCX_PRESERVED_V1 {
        return Err(inconsistent(
            file.id,
            format!("current epoch has format profile {:?}", row.format_profile),
        ));
    }
    let version = AssetVersionRepository::new(conn)
        .current(
            "preserved_documents",
            row.record_id,
            AssetKind::PreservedDocumentOriginal,
        )?
        .ok_or_else(|| inconsistent(file.id, "the current epoch has no catalogued original"))?;
    if version.sha256 != row.original_sha256 || version.bytes != row.original_bytes {
        return Err(inconsistent(
            file.id,
            "the catalogued original disagrees with the preserved row",
        ));
    }
    let bytes = store.read_verified(
        &version.storage_relative_path,
        &version.sha256,
        version.bytes as u64,
    )?;
    let document = DocxPreservedDocument::parse(&bytes, DocxArchiveLimits::default())?;
    if document.package_sha256() != row.original_sha256 {
        return Err(inconsistent(
            file.id,
            "the original package digest disagrees with the preserved row",
        ));
    }
    let skeletons = document.target_skeletons_v1()?;
    Ok(CurrentOriginal {
        row,
        document_epoch,
        document,
        skeletons,
    })
}

/// One snapshot per segment from its committed pair and its binding. The
/// engine's coverage check decides whether the set is complete.
fn snapshots(
    file_id: Uuid,
    original: &CurrentOriginal,
    segments: &[Segment],
) -> Result<Vec<DocxSegmentTargetSnapshotV1>> {
    let package_sha256 = original.document.package_sha256();
    let mut out = Vec::with_capacity(segments.len());
    for segment in segments {
        let binding = segment_unit_binding(segment)?
            .ok_or_else(|| inconsistent(file_id, format!("segment {} is unbound", segment.id)))?;
        if binding.document_epoch != original.document_epoch {
            return Err(DocxTargetError::StaleDocumentEpoch.into());
        }
        if binding.package_sha256 != package_sha256 {
            return Err(DocxTargetError::WrongFile.into());
        }
        let skeleton = original
            .skeletons
            .unit(&binding.part_uri, &binding.paragraph_path)?;
        // The editor stores what the translator typed, in the display form
        // the source is shown in (`<g id="1">…</g>`); the engine takes a
        // canonical target graph, authored from it here.
        let target = if segment.target_present && is_display_form(&segment.target) {
            author_docx_display_target_v1(
                &DocxTargetAuthoringContextV1 {
                    segment_id: segment.id,
                    expected_segment_revision: segment.revision,
                    document_epoch: original.document_epoch,
                    source_graph_sha256: skeleton.source_graph_sha256.clone(),
                    target_skeleton_sha256: skeleton.target_skeleton_sha256.clone(),
                },
                skeleton,
                &segment.source,
                &segment.target,
            )
            .map_err(|error| match error {
                DocxTargetError::MalformedTargetGraph(detail) => DocxTargetError::MalformedTargetGraph(format!(
                    "line {} ({detail})",
                    segment.index + 1
                )),
                other => other,
            })?
            .target
        } else {
            segment.target.clone()
        };
        out.push(DocxSegmentTargetSnapshotV1 {
            segment_id: segment.id,
            segment_index: segment.index as usize,
            segment_revision: segment.revision,
            target,
            target_present: segment.target_present,
            part_uri: binding.part_uri,
            paragraph_path: binding.paragraph_path,
            source_graph_sha256: binding.source_graph_sha256,
            target_skeleton_sha256: skeleton.target_skeleton_sha256.clone(),
        });
    }
    Ok(out)
}

/// Whether a stored DOCX target is in the editor's display form rather than
/// canonical: a canonical graph always wraps its text in `<t>` inside a `<c>`
/// container, and a display form never does.
fn is_display_form(target: &str) -> bool {
    !target.is_empty() && !target.contains("<c ") && !target.contains("<t>")
}

fn staging_directory(destination: &Path) -> PathBuf {
    match destination.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

fn staging_path(destination: &Path) -> PathBuf {
    let name = destination
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("export");
    staging_directory(destination).join(format!(
        "{name}{EXPORT_STAGING_MARKER}{}{EXPORT_STAGING_SUFFIX}",
        Uuid::new_v4()
    ))
}

fn is_staging_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.contains(EXPORT_STAGING_MARKER) && name.ends_with(EXPORT_STAGING_SUFFIX))
}

fn sweep_staging(directory: &Path, older_than: Option<Duration>) -> std::io::Result<Vec<PathBuf>> {
    let mut removed = Vec::new();
    let entries = match std::fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(removed),
        Err(error) => return Err(error),
    };
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() || !is_staging_file(&path) {
            continue;
        }
        if let Some(age) = older_than {
            let modified = entry.metadata()?.modified()?;
            let old_enough = std::time::SystemTime::now()
                .duration_since(modified)
                .map(|elapsed| elapsed >= age)
                .unwrap_or(false);
            if !old_enough {
                continue;
            }
        }
        std::fs::remove_file(&path)?;
        removed.push(path);
    }
    removed.sort();
    Ok(removed)
}

/// Remove export staging files left in `directory` by a crash between render
/// and publish. Only files carrying the staging marker are touched.
pub fn sweep_orphaned_export_staging(directory: &Path) -> std::io::Result<Vec<PathBuf>> {
    sweep_staging(directory, None)
}

fn export_docx_preserved_with_failpoint(
    db: &Database,
    store: &AssetStore,
    request: &DocxExportRequest<'_>,
    after_render: Option<FailPoint<'_>>,
) -> Result<DocxExportReceipt> {
    let destination = request.destination;
    // Orphans of a crashed earlier export beside this destination.
    sweep_staging(&staging_directory(destination), Some(STALE_STAGING_AGE))?;

    // The lease: one IMMEDIATE transaction held from snapshot to publish.
    // Every writer goes through SQLite's single write lock, so no target
    // edit, epoch replacement or deletion can commit meanwhile.
    let mut conn = db.get()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let file = load_file(&tx, request.file_id)?;
    require_docx(&file)?;
    let segments = load_segments(&tx, file.id)?;
    let original = load_current_original(&tx, store, &file, &segments)?;

    for (segment_id, expected) in request.expected_revisions {
        let segment = segments
            .iter()
            .find(|segment| segment.id == *segment_id)
            .ok_or_else(|| {
                DocxDeliveryError::Validation(format!(
                    "expected revision names segment {segment_id}, which is not in file {}",
                    file.id
                ))
            })?;
        if segment.revision != *expected {
            return Err(DocxDeliveryError::StaleSegmentRevision {
                segment_id: *segment_id,
                expected: *expected,
                actual: segment.revision,
            });
        }
    }

    let snapshots = snapshots(file.id, &original, &segments)?;
    let coverage = verify_docx_target_coverage_v1(
        &original.document,
        &original.skeletons,
        original.document_epoch,
        &snapshots,
        DocxTargetCodecLimitsV1::default(),
    )?;
    let lease = DocxExportLease::unguarded(original.document.package_sha256(), original.document_epoch);
    let plan = prepare_docx_export_v1(&lease, &original.skeletons, coverage)?;

    let staged_path = staging_path(destination);
    let discard = |result: Result<DocxExportReceipt>| {
        if result.is_err() && staged_path.exists() {
            let _ = std::fs::remove_file(&staged_path);
        }
        result
    };
    let staged = match render_docx_export_v1(&original.document, &original.skeletons, &plan, &staged_path) {
        Ok(staged) => staged,
        Err(error) => return discard(Err(error.into())),
    };
    if let Some(fail_point) = after_render {
        if let Err(error) = fail_point() {
            return discard(Err(error));
        }
    }
    let receipt = match publish_docx_export_v1(
        &lease,
        &original.document,
        &original.skeletons,
        staged,
        destination,
    ) {
        Ok(receipt) => receipt,
        Err(error) => return discard(Err(error.into())),
    };
    // Nothing was written to the database; releasing the lease is a rollback.
    drop(tx);

    Ok(DocxExportReceipt {
        file_id: file.id,
        project_id: file.project_id,
        document_epoch: receipt.document_epoch,
        source_package_sha256: receipt.source_package_sha256,
        output_package_sha256: receipt.output_package_sha256,
        byte_length: receipt.byte_length,
        changed_paragraph_count: receipt.changed_paragraph_count,
        changed: receipt.changed,
        unit_manifest_sha256: original.row.unit_manifest_sha256,
        witnesses: receipt
            .witnesses
            .into_iter()
            .map(|witness| DocxExportWitness {
                segment_id: witness.segment_id,
                segment_revision: witness.segment_revision,
                target_graph_sha256: witness.target_graph_sha256,
            })
            .collect(),
        destination: destination.to_path_buf(),
    })
}

// ---------------------------------------------------------------------------
// Legacy conversion
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DocxReviewReason {
    /// Several manifest units, or several legacy segments, share this
    /// flattened source text.
    DuplicateSourceText,
    /// A legacy segment's source matches no manifest unit.
    NoMatchingUnit,
    /// A non-blank manifest unit matches no legacy segment.
    NoMatchingSegment,
    /// Matched pairs are not in manifest order.
    OrderMismatch,
    /// A nonempty legacy target has no unique writable interval.
    PlacementRequired,
    /// A present legacy target sits on a unit the engine cannot edit.
    LockedUnit,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DocxReviewItem {
    pub reason: DocxReviewReason,
    pub unit_index: Option<usize>,
    pub part_uri: Option<String>,
    pub paragraph_path: Option<String>,
    pub segment_ids: Vec<Uuid>,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DocxConversionReview {
    pub file_id: Uuid,
    pub items: Vec<DocxReviewItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DocxConversionReceipt {
    pub file_id: Uuid,
    pub record_id: Uuid,
    pub document_epoch: Uuid,
    pub package_sha256: String,
    pub bound_segments: usize,
    pub created_segments: usize,
    pub converted_targets: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum DocxConversionOutcome {
    Converted(DocxConversionReceipt),
    /// Ambiguity: nothing was written; every ambiguous unit is listed.
    Review(DocxConversionReview),
}

/// One manifest unit as the legacy parser would have flattened it.
struct LegacyUnit {
    index: usize,
    part_uri: String,
    paragraph_path: String,
    /// Concatenated text-slot sources, the legacy parser's paragraph string.
    plain: String,
    annotated: String,
    source_graph_sha256: String,
}

impl LegacyUnit {
    /// The legacy parser dropped paragraphs whose text trimmed to nothing,
    /// so such a unit legitimately has no legacy segment.
    fn blank(&self) -> bool {
        self.plain.trim().is_empty()
    }

    fn item(&self, reason: DocxReviewReason, segment_ids: Vec<Uuid>, detail: String) -> DocxReviewItem {
        DocxReviewItem {
            reason,
            unit_index: Some(self.index),
            part_uri: Some(self.part_uri.clone()),
            paragraph_path: Some(self.paragraph_path.clone()),
            segment_ids,
            detail,
        }
    }
}

/// A planned row write, computed before anything is written.
enum PlannedRow {
    Bind {
        segment: Segment,
        target: String,
        target_present: bool,
        binding: DecodedDocxUnitBindingV1,
    },
    Create(Segment),
}

/// Exact source-text reconciliation in manifest order. Any ambiguity is a
/// review outcome; no filename, ordinal or first-match fallback exists.
fn reconcile_legacy(
    file_id: Uuid,
    document_epoch: Uuid,
    document: &DocxPreservedDocument,
    skeletons: &VerifiedDocxTargetSkeletonSetV1,
    segments: &[Segment],
) -> Result<std::result::Result<Vec<PlannedRow>, DocxConversionReview>> {
    let package_sha256 = document.package_sha256().to_owned();
    let mut units = Vec::with_capacity(document.paragraph_manifests_v1().len());
    for (index, manifest) in document.paragraph_manifests_v1().iter().enumerate() {
        let plain: String = manifest
            .items
            .iter()
            .filter_map(|item| match item {
                DocxParagraphItemV1::TextSlot { source, .. } => Some(source.as_str()),
                DocxParagraphItemV1::OpaqueCode { .. } => None,
            })
            .collect();
        units.push(LegacyUnit {
            index,
            part_uri: manifest.part_uri.clone(),
            paragraph_path: manifest.paragraph_path.clone(),
            plain,
            annotated: DocxPreservedDocument::annotated_source_v1(manifest),
            source_graph_sha256: document.source_graph_sha256_v1(manifest)?,
        });
    }

    let mut items = Vec::new();
    let mut by_text: HashMap<&str, Vec<usize>> = HashMap::new();
    for unit in units.iter().filter(|unit| !unit.blank()) {
        by_text.entry(unit.plain.as_str()).or_default().push(unit.index);
    }
    let segments_by_text = |text: &str| -> Vec<Uuid> {
        segments
            .iter()
            .filter(|segment| segment.source == text)
            .map(|segment| segment.id)
            .collect()
    };
    // Duplicate flattened text among units, or among legacy segments.
    for unit in units.iter().filter(|unit| !unit.blank()) {
        let unit_matches = &by_text[unit.plain.as_str()];
        let segment_matches = segments_by_text(&unit.plain);
        if unit_matches.len() > 1 {
            items.push(unit.item(
                DocxReviewReason::DuplicateSourceText,
                segment_matches,
                format!("{} units flatten to the same source text", unit_matches.len()),
            ));
        } else if segment_matches.len() > 1 {
            items.push(unit.item(
                DocxReviewReason::DuplicateSourceText,
                segment_matches,
                "several legacy segments carry this unit's source text".into(),
            ));
        } else if segment_matches.is_empty() {
            items.push(unit.item(
                DocxReviewReason::NoMatchingSegment,
                Vec::new(),
                "no legacy segment carries this unit's source text".into(),
            ));
        }
    }
    for segment in segments {
        if !by_text.contains_key(segment.source.as_str()) {
            items.push(DocxReviewItem {
                reason: DocxReviewReason::NoMatchingUnit,
                unit_index: None,
                part_uri: None,
                paragraph_path: None,
                segment_ids: vec![segment.id],
                detail: "the legacy source text matches no manifest unit".into(),
            });
        }
    }
    if !items.is_empty() {
        return Ok(Err(DocxConversionReview { file_id, items }));
    }

    // Every pair is unique now; it must also be in manifest order.
    let mut pairs: Vec<(&Segment, &LegacyUnit)> = segments
        .iter()
        .map(|segment| (segment, &units[by_text[segment.source.as_str()][0]]))
        .collect();
    for window in pairs.windows(2) {
        let (left, right) = (&window[0], &window[1]);
        if right.1.index <= left.1.index {
            items.push(right.1.item(
                DocxReviewReason::OrderMismatch,
                vec![left.0.id, right.0.id],
                "legacy segment order disagrees with manifest order".into(),
            ));
        }
    }
    if !items.is_empty() {
        return Ok(Err(DocxConversionReview { file_id, items }));
    }
    pairs.sort_by_key(|(_, unit)| unit.index);

    // Targets go through the authoring API; ambiguity is review, never a
    // guess. Absent stays absent.
    let mut planned: Vec<Option<PlannedRow>> = (0..units.len()).map(|_| None).collect();
    for (segment, unit) in &pairs {
        let skeleton = skeletons.unit(&unit.part_uri, &unit.paragraph_path)?;
        let context = DocxTargetAuthoringContextV1 {
            segment_id: segment.id,
            expected_segment_revision: segment.revision,
            document_epoch,
            source_graph_sha256: skeleton.source_graph_sha256.clone(),
            target_skeleton_sha256: skeleton.target_skeleton_sha256.clone(),
        };
        let authored = match (segment.target_present, segment.target.is_empty()) {
            (false, _) => Ok((String::new(), false)),
            (true, true) => author_docx_target_v1(&context, skeleton, DocxTargetIntentV1::Clear)
                .map(|state| (state.target, state.target_present)),
            (true, false) => author_docx_plain_target_v1(
                &context,
                skeleton,
                &segment.target,
                DocxPlainTextPlacementV1::OnlyWritableTextInterval,
            )
            .map(|state| (state.target, state.target_present)),
        };
        let (target, target_present) = match authored {
            Ok(pair) => pair,
            Err(DocxTargetError::AmbiguousTextPlacement) => {
                items.push(unit.item(
                    DocxReviewReason::PlacementRequired,
                    vec![segment.id],
                    "the legacy target has more than one writable text interval".into(),
                ));
                continue;
            }
            Err(
                error @ (DocxTargetError::UnsupportedVisibleOpaque(_)
                | DocxTargetError::UnsupportedAnchorTopology(_)
                | DocxTargetError::UnsupportedFixedOccurrenceTopology(_)),
            ) => {
                items.push(unit.item(
                    DocxReviewReason::LockedUnit,
                    vec![segment.id],
                    error.to_string(),
                ));
                continue;
            }
            Err(error) => return Err(error.into()),
        };
        planned[unit.index] = Some(PlannedRow::Bind {
            segment: (*segment).clone(),
            target,
            target_present,
            binding: DecodedDocxUnitBindingV1 {
                document_epoch,
                package_sha256: package_sha256.clone(),
                part_uri: unit.part_uri.clone(),
                paragraph_path: unit.paragraph_path.clone(),
                source_graph_sha256: unit.source_graph_sha256.clone(),
            },
        });
    }
    if !items.is_empty() {
        return Ok(Err(DocxConversionReview { file_id, items }));
    }
    let project_id = segments.first().map(|segment| segment.project_id);
    let mut rows = Vec::with_capacity(units.len());
    for (unit, slot) in units.iter().zip(planned) {
        match slot {
            Some(row) => rows.push(row),
            None => {
                debug_assert!(unit.blank(), "a non-blank unit without a pair was reviewed above");
                let project_id = project_id.ok_or_else(|| {
                    inconsistent(file_id, "a legacy DOCX file without segments cannot be converted")
                })?;
                let mut segment = Segment::new(file_id, project_id, unit.index as u32, unit.annotated.clone());
                segment.metadata.properties.insert(
                    DOCX_UNIT_BINDING_KEY.into(),
                    DecodedDocxUnitBindingV1 {
                        document_epoch,
                        package_sha256: package_sha256.clone(),
                        part_uri: unit.part_uri.clone(),
                        paragraph_path: unit.paragraph_path.clone(),
                        source_graph_sha256: unit.source_graph_sha256.clone(),
                    }
                    .encode(),
                );
                rows.push(PlannedRow::Create(segment));
            }
        }
    }
    Ok(Ok(rows))
}

/// Convert a legacy DOCX file to a preserved one. The original bytes are
/// read from `original` when given, else from the file's project path; a
/// format-2 archive is not consulted here.
///
/// Every decision is made before any write. Success registers the epoch
/// and rewrites the segment rows — index, annotated source, converted
/// target pair, binding — in one revision-checked IMMEDIATE transaction
/// (packet L00-02, item 3): a revision that moved meanwhile rolls the
/// epoch back with the rows, so no epoch is ever registered without its
/// bindings.
pub fn convert_legacy_docx_project(
    db: &Database,
    store: &AssetStore,
    file_id: Uuid,
    original: Option<&Path>,
) -> Result<DocxConversionOutcome> {
    let (file, segments) = {
        let conn = db.get()?;
        let file = load_file(&conn, file_id)?;
        require_docx(&file)?;
        let segments = load_segments(&conn, file_id)?;
        let preserved = PreservedDocumentRepository::new(&conn).current_for_file(file_id)?;
        match classify(file_id, preserved.as_ref(), &segments)? {
            DocxFileBinding::Legacy => {}
            DocxFileBinding::Preserved { document_epoch, .. } => {
                return Err(DocxDeliveryError::AlreadyPreserved {
                    file_id,
                    document_epoch,
                })
            }
            DocxFileBinding::Inconsistent { reason } => return Err(inconsistent(file_id, reason)),
        }
        (file, segments)
    };

    let original_path = original
        .map(Path::to_path_buf)
        .unwrap_or_else(|| file.project_path.join(&file.relative_path));
    let bytes = std::fs::read(&original_path).map_err(|_| DocxDeliveryError::OriginalUnavailable {
        file_id,
        path: original_path.clone(),
    })?;
    let document = DocxPreservedDocument::parse(&bytes, DocxArchiveLimits::default())?;
    let skeletons = document.target_skeletons_v1()?;
    let document_epoch = Uuid::new_v4();
    let rows = match reconcile_legacy(file_id, document_epoch, &document, &skeletons, &segments)? {
        Ok(rows) => rows,
        Err(review) => return Ok(DocxConversionOutcome::Review(review)),
    };
    let annotated: Vec<String> = document
        .paragraph_manifests_v1()
        .iter()
        .map(DocxPreservedDocument::annotated_source_v1)
        .collect();

    let manifest = DocxRetainedManifestVerifier::derive_manifest(&bytes, document_epoch)?;
    let mut conn = db.get()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut staged = StagedPaths::default();
    let outcome = convert_legacy_rows_in_tx(
        &tx,
        store,
        &mut staged,
        &file,
        document_epoch,
        bytes,
        manifest,
        rows,
        &annotated,
    );
    match outcome {
        Ok(receipt) => {
            tx.commit()?;
            Ok(DocxConversionOutcome::Converted(receipt))
        }
        Err(error) => {
            drop(tx);
            staged.discard(store, &conn);
            Err(error)
        }
    }
}

/// The write half of the conversion, inside the caller's transaction.
#[allow(clippy::too_many_arguments)]
fn convert_legacy_rows_in_tx(
    tx: &Connection,
    store: &AssetStore,
    staged: &mut StagedPaths,
    file: &FileRow,
    document_epoch: Uuid,
    bytes: Vec<u8>,
    manifest: String,
    rows: Vec<PlannedRow>,
    annotated: &[String],
) -> Result<DocxConversionReceipt> {
    let file_id = file.id;
    let record = register_preserved_original_in_tx(
        tx,
        store,
        staged,
        PreservedOriginalRequest {
            project_id: file.project_id,
            file_id,
            role: AssetRole::Current,
            format_profile: DOCX_PRESERVED_V1.into(),
            document_epoch: DocumentEpoch::Uuid(document_epoch),
            original_generation: document_epoch,
            original_bytes: bytes,
            source_binding_manifest: manifest,
        },
        &DocxRetainedManifestVerifier,
    )?;

    let mut bound_segments = 0usize;
    let mut created_segments = 0usize;
    let mut converted_targets = 0usize;
    for (index, row) in rows.into_iter().enumerate() {
        match row {
            PlannedRow::Bind {
                mut segment,
                target,
                target_present,
                binding,
            } => {
                let changed = (target.as_str(), target_present)
                    != (segment.target.as_str(), segment.target_present);
                if segment.target_present {
                    converted_targets += 1;
                }
                segment
                    .metadata
                    .properties
                    .insert(DOCX_UNIT_BINDING_KEY.into(), binding.encode());
                let affected = tx.execute(
                    "UPDATE segments
                     SET idx = ?, source = ?, target = ?, target_present = ?, metadata = ?,
                         edit_revision = edit_revision + ?,
                         modified_at = strftime('%Y-%m-%dT%H:%M:%SZ','now')
                     WHERE id = ? AND edit_revision = ?",
                    params![
                        index as u32,
                        annotated[index],
                        target,
                        target_present,
                        serde_json::to_string(&segment.metadata)?,
                        i64::from(changed),
                        segment.id.to_string(),
                        segment.revision,
                    ],
                )?;
                if affected != 1 {
                    return Err(inconsistent(
                        file_id,
                        format!(
                            "segment {} moved from revision {} during conversion; nothing was written",
                            segment.id, segment.revision
                        ),
                    ));
                }
                bound_segments += 1;
            }
            PlannedRow::Create(segment) => {
                insert_segment(tx, &segment)?;
                created_segments += 1;
            }
        }
    }
    tx.execute(
        "UPDATE project_files SET metadata = ?, modified_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = ?",
        params![
            serde_json::to_string(&preserved_file_metadata(tx, file_id, document_epoch, &record.original_sha256)?)?,
            file_id.to_string(),
        ],
    )?;

    Ok(DocxConversionReceipt {
        file_id,
        record_id: record.record_id,
        document_epoch,
        package_sha256: record.original_sha256,
        bound_segments,
        created_segments,
        converted_targets,
    })
}

/// The file's metadata with the explicit preserved-profile keys set.
fn preserved_file_metadata(
    conn: &Connection,
    file_id: Uuid,
    document_epoch: Uuid,
    package_sha256: &str,
) -> Result<HashMap<String, String>> {
    let stored: Option<String> = conn
        .query_row(
            "SELECT metadata FROM project_files WHERE id = ?",
            [file_id.to_string()],
            |row| row.get(0),
        )
        .optional()?
        .flatten();
    let mut metadata: HashMap<String, String> = stored
        .as_deref()
        .map(serde_json::from_str)
        .transpose()?
        .unwrap_or_default();
    metadata.insert(
        crate::parser::FORMAT_PROFILE_KEY.into(),
        crate::parser::DOCX_PRESERVED_V1_PROFILE.into(),
    );
    metadata.insert(
        crate::parser::docx::DOCX_DOCUMENT_EPOCH_KEY.into(),
        document_epoch.to_string(),
    );
    metadata.insert(
        crate::parser::docx::DOCX_PACKAGE_SHA256_KEY.into(),
        package_sha256.to_owned(),
    );
    Ok(metadata)
}
