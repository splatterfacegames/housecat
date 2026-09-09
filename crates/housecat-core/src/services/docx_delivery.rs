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

use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db::archive_store::{
    AssetKind, AssetRole, AssetStore, AssetVersionRepository, ArchiveStoreError,
    DocumentEpoch, DocxRetainedManifestVerifier, PreservedDocumentRepository,
    PreservedDocumentRow, DOCX_PRESERVED_V1,
};
use crate::db::{Database, DbError, SegmentRepository};
use crate::models::{FileFormat, Segment};
use crate::parser::docx::{
    author_docx_plain_target_v1, author_docx_target_v1, prepare_docx_export_v1,
    publish_docx_export_v1, render_docx_export_v1, verify_docx_target_coverage_v1,
    DocxArchiveLimits, DocxExportLease, DocxPlainTextPlacementV1, DocxPreservedDocument,
    DocxSegmentTargetSnapshotV1, DocxTargetAuthoringContextV1, DocxTargetCapabilityV1,
    DocxTargetCodecLimitsV1, DocxTargetError, DocxTargetIntentV1, DocxTargetUnitWitnessV1,
    VerifiedDocxTargetSkeletonSetV1,
};
use crate::parser::{ParserError, DOCX_PRESERVED_V1_PROFILE, FORMAT_PROFILE_KEY};
use crate::services::assets::{AssetProducers, PreservedOriginalRequest};

#[cfg(test)]
#[path = "docx_delivery_tests.rs"]
mod tests;

/// The one segment property that carries a preserved DOCX unit binding.
pub const DOCX_UNIT_BINDING_KEY: &str = "housecat:docx-unit";
const DOCX_UNIT_BINDING_SCHEMA: &str = "housecat.docx.unit";
const DOCX_UNIT_BINDING_VERSION: u64 = 1;

/// The name adapters must surface when a legacy project needs conversion.
pub const LEGACY_CONVERSION_ENTRY: &str = "convert_legacy_docx_project";

/// Marker in the name of an export staging file beside its destination.
const EXPORT_STAGING_MARKER: &str = ".housecat-export-";
const EXPORT_STAGING_SUFFIX: &str = ".tmp";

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

// ---------------------------------------------------------------------------
// Unit binding
// ---------------------------------------------------------------------------

/// Wire shape of the `housecat:docx-unit` property. Field order is
/// alphabetical so the encoding is canonical; the decoder is strict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DocxUnitBindingWireV1 {
    document_epoch: String,
    package_sha256: String,
    paragraph_path: String,
    part_uri: String,
    schema: String,
    source_graph_sha256: String,
    version: u64,
}

/// A strictly decoded unit binding: the segment's structural evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedDocxUnitBindingV1 {
    pub document_epoch: Uuid,
    pub package_sha256: String,
    pub part_uri: String,
    pub paragraph_path: String,
    pub source_graph_sha256: String,
}

impl DecodedDocxUnitBindingV1 {
    pub fn encode(&self) -> String {
        serde_json::to_string(&DocxUnitBindingWireV1 {
            document_epoch: self.document_epoch.to_string(),
            package_sha256: self.package_sha256.clone(),
            paragraph_path: self.paragraph_path.clone(),
            part_uri: self.part_uri.clone(),
            schema: DOCX_UNIT_BINDING_SCHEMA.into(),
            source_graph_sha256: self.source_graph_sha256.clone(),
            version: DOCX_UNIT_BINDING_VERSION,
        })
        .expect("binding wire shape serializes")
    }

    pub fn decode(json: &str) -> std::result::Result<Self, String> {
        let _ = json;
        todo!("L07-03")
    }

    /// The binding of a segment, if it carries one. A present but malformed
    /// binding is an error, never "unbound".
    pub fn from_segment(segment: &Segment) -> Result<Option<Self>> {
        let _ = segment;
        todo!("L07-03")
    }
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

/// Import a DOCX as a preserved file of `project_id`: parse it with the
/// preserved engine, register the original as the file's current epoch with
/// its verified source-binding manifest, and insert one absent segment per
/// manifest unit with its unit binding.
pub fn import_docx_preserved(
    db: &Database,
    store: &AssetStore,
    project_id: Uuid,
    source_path: &Path,
) -> Result<DocxImportReceipt> {
    let _ = (db, store, project_id, source_path);
    todo!("L07-03")
}

// ---------------------------------------------------------------------------
// Legacy detection
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DocxFileBinding {
    /// The file has a current preserved epoch.
    Preserved {
        document_epoch: Uuid,
        record_id: Uuid,
    },
    /// No preserved row and no bound segment: a project imported before
    /// preserved delivery landed.
    Legacy,
    /// No preserved row but at least one bound segment, or the reverse.
    Inconsistent { reason: String },
}

/// Classify a DOCX file from its rows alone.
pub fn docx_file_binding(db: &Database, file_id: Uuid) -> Result<DocxFileBinding> {
    let _ = (db, file_id);
    todo!("L07-03")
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

fn export_docx_preserved_with_failpoint(
    db: &Database,
    store: &AssetStore,
    request: &DocxExportRequest<'_>,
    after_render: Option<FailPoint<'_>>,
) -> Result<DocxExportReceipt> {
    let _ = (db, store, request, after_render);
    todo!("L07-03")
}

/// Remove export staging files left in `directory` by a crash between render
/// and publish. Only files carrying the staging marker are touched.
pub fn sweep_orphaned_export_staging(directory: &Path) -> std::io::Result<Vec<PathBuf>> {
    let _ = directory;
    todo!("L07-03")
}

// ---------------------------------------------------------------------------
// Legacy conversion
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DocxReviewReason {
    /// Several manifest units share this flattened source text.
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

/// Convert a legacy DOCX file to a preserved one. The original bytes are
/// read from `original` when given, else from the file's project path.
pub fn convert_legacy_docx_project(
    db: &Database,
    store: &AssetStore,
    file_id: Uuid,
    original: Option<&Path>,
) -> Result<DocxConversionOutcome> {
    let _ = (db, store, file_id, original);
    todo!("L07-03")
}
