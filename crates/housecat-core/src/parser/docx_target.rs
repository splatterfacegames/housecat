//! Pure preserved-DOCX target graph, authoring, coverage, and write engine.
//!
//! The module is a child of `docx_preserved`, so verified values can retain
//! private immutable XML/package ranges without exposing them as a second
//! target authority. It has no database or persistence access; everything
//! here is derived from the immutable package and explicit typed input.
//!
//! Layout: this file holds the frozen public types and error model; the
//! child modules hold the skeleton builder (`skeleton`), the canonical codec,
//! validation and authoring (`codec`), and the staged writer (`writer`).

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::ops::Range;

use uuid::Uuid;

use super::{DocxOpaqueKindV1, DocxPreservedDocument};

#[path = "docx_target_codec.rs"]
mod codec;
#[path = "docx_target_skeleton.rs"]
mod skeleton;
#[cfg(test)]
#[path = "docx_target_tests.rs"]
mod tests;
#[path = "docx_target_writer.rs"]
mod writer;
#[path = "docx_target_display.rs"]
mod display;

pub use display::author_docx_display_target_v1;

pub use codec::{
    author_docx_plain_target_v1, author_docx_target_v1, decode_docx_target_fragment_v1,
    encode_docx_target_fragment_v1, project_docx_target_v1,
};

/// Typed, stable failure model. Public adapters map these to machine codes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocxTargetError {
    MalformedTargetGraph(String),
    NonCanonicalTargetGraph,
    InvalidXmlCharacter,
    TargetLimitExceeded(&'static str),
    UnknownReference(String),
    ReferenceKindMismatch(String),
    DuplicateReference(String),
    MissingReference(String),
    InvalidContainerParent(String),
    UnbalancedContainer,
    UnbalancedAnchorPair,
    UnsupportedAnchorTopology(String),
    UnsupportedFixedOccurrenceTopology(String),
    UnsupportedMovement(String),
    UnsupportedPointCodeCarrier(String),
    UnsupportedVisibleOpaque(String),
    NamespaceClosureConflict(String),
    AmbiguousTextPlacement,
    LegacyOriginalUnavailable,
    LegacySourceReconciliationFailed,
    LegacyPlacementRequired,
    SourceCoverageMismatch(String),
    TargetCoverageMismatch(String),
    WrongFile,
    WrongUnit,
    StaleDocumentEpoch,
    StaleSourceGraph,
    StaleTargetSkeleton,
    StaleSegmentRevision,
    OperationIdReused,
    ExportLeaseLost,
    OutputValidationFailed(String),
    Io(String),
}

impl fmt::Display for DocxTargetError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MalformedTargetGraph(value) => {
                write!(formatter, "malformed DOCX target graph: {value}")
            }
            Self::NonCanonicalTargetGraph => write!(formatter, "noncanonical DOCX target graph"),
            Self::InvalidXmlCharacter => {
                write!(formatter, "DOCX target contains an invalid XML character")
            }
            Self::TargetLimitExceeded(subject) => {
                write!(formatter, "DOCX target limit exceeded for {subject}")
            }
            Self::UnknownReference(value) => {
                write!(formatter, "unknown DOCX target reference {value}")
            }
            Self::ReferenceKindMismatch(value) => {
                write!(formatter, "wrong DOCX target reference kind {value}")
            }
            Self::DuplicateReference(value) => {
                write!(formatter, "duplicate DOCX target reference {value}")
            }
            Self::MissingReference(value) => {
                write!(formatter, "missing DOCX target reference {value}")
            }
            Self::InvalidContainerParent(value) => {
                write!(formatter, "invalid DOCX target parent: {value}")
            }
            Self::UnbalancedContainer => write!(formatter, "unbalanced DOCX target container"),
            Self::UnbalancedAnchorPair => write!(formatter, "unbalanced DOCX target anchor pair"),
            Self::UnsupportedAnchorTopology(value) => {
                write!(formatter, "unsupported DOCX anchor topology: {value}")
            }
            Self::UnsupportedFixedOccurrenceTopology(value) => {
                write!(formatter, "unsupported fixed DOCX occurrence: {value}")
            }
            Self::UnsupportedMovement(value) => {
                write!(formatter, "unsupported DOCX target movement: {value}")
            }
            Self::UnsupportedPointCodeCarrier(value) => {
                write!(formatter, "unsupported DOCX point-code carrier: {value}")
            }
            Self::UnsupportedVisibleOpaque(value) => {
                write!(formatter, "unexposed visible DOCX content: {value}")
            }
            Self::NamespaceClosureConflict(value) => {
                write!(formatter, "DOCX namespace closure conflict: {value}")
            }
            Self::AmbiguousTextPlacement => {
                write!(formatter, "DOCX target text placement is ambiguous")
            }
            Self::LegacyOriginalUnavailable => {
                write!(formatter, "legacy DOCX original unavailable")
            }
            Self::LegacySourceReconciliationFailed => {
                write!(formatter, "legacy DOCX source reconciliation failed")
            }
            Self::LegacyPlacementRequired => write!(formatter, "legacy DOCX placement required"),
            Self::SourceCoverageMismatch(value) => {
                write!(formatter, "DOCX source coverage mismatch: {value}")
            }
            Self::TargetCoverageMismatch(value) => {
                write!(formatter, "DOCX target coverage mismatch: {value}")
            }
            Self::WrongFile => write!(formatter, "DOCX target belongs to another file"),
            Self::WrongUnit => write!(formatter, "DOCX target belongs to another unit"),
            Self::StaleDocumentEpoch => write!(formatter, "stale DOCX document epoch"),
            Self::StaleSourceGraph => write!(formatter, "stale DOCX source graph"),
            Self::StaleTargetSkeleton => write!(formatter, "stale DOCX target skeleton"),
            Self::StaleSegmentRevision => write!(formatter, "stale DOCX segment revision"),
            Self::OperationIdReused => write!(formatter, "DOCX operation ID reused"),
            Self::ExportLeaseLost => write!(formatter, "DOCX export lease lost"),
            Self::OutputValidationFailed(value) => {
                write!(formatter, "DOCX output validation failed: {value}")
            }
            Self::Io(value) => write!(formatter, "DOCX target I/O error: {value}"),
        }
    }
}

impl std::error::Error for DocxTargetError {}

impl From<std::io::Error> for DocxTargetError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value.to_string())
    }
}

/// Codec resource bounds. Values above the frozen hard caps are clamped, so
/// an adapter cannot raise them from user input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocxTargetCodecLimitsV1 {
    pub max_fragment_bytes: u64,
    pub max_nodes: u64,
    pub max_depth: u32,
    pub max_decoded_text_bytes: u64,
}

impl DocxTargetCodecLimitsV1 {
    /// Frozen hard caps. None exceeds the corresponding preserved-engine
    /// allocation budget (64 MiB member, 1,000,000 XML nodes, depth 512).
    pub const HARD_MAX_FRAGMENT_BYTES: u64 = 16 * 1024 * 1024;
    pub const HARD_MAX_NODES: u64 = 1_000_000;
    pub const HARD_MAX_DEPTH: u32 = 512;
    pub const HARD_MAX_DECODED_TEXT_BYTES: u64 = 16 * 1024 * 1024;

    pub fn clamped(self) -> Self {
        Self {
            max_fragment_bytes: self.max_fragment_bytes.min(Self::HARD_MAX_FRAGMENT_BYTES),
            max_nodes: self.max_nodes.min(Self::HARD_MAX_NODES),
            max_depth: self.max_depth.min(Self::HARD_MAX_DEPTH),
            max_decoded_text_bytes: self
                .max_decoded_text_bytes
                .min(Self::HARD_MAX_DECODED_TEXT_BYTES),
        }
    }
}

impl Default for DocxTargetCodecLimitsV1 {
    fn default() -> Self {
        Self {
            max_fragment_bytes: Self::HARD_MAX_FRAGMENT_BYTES,
            max_nodes: Self::HARD_MAX_NODES,
            max_depth: Self::HARD_MAX_DEPTH,
            max_decoded_text_bytes: Self::HARD_MAX_DECODED_TEXT_BYTES,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DocxTargetBoundaryIdV1 {
    Anchor(String),
    OpaqueCode(String),
    FixedOccurrence(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocxTargetContainerKindV1 {
    Hyperlink,
    Run,
    InlineSdt,
    SmartTag,
    CustomXml,
    Direction,
    BidiOverride,
}

impl DocxTargetContainerKindV1 {
    pub(crate) fn digest_tag(self) -> u8 {
        match self {
            Self::Hyperlink => 1,
            Self::Run => 2,
            Self::InlineSdt => 3,
            Self::SmartTag => 4,
            Self::CustomXml => 5,
            Self::Direction => 6,
            Self::BidiOverride => 7,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocxTargetContainerMovementV1 {
    Reorderable,
    FixedSemanticBoundary,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocxTargetContainerParentV1 {
    Paragraph,
    Container(String),
}

/// Ordered so that a derived `Ord` matches the frozen catalog order:
/// `Default` before `Named`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum DocxNamespacePrefixV1 {
    Default,
    Named(String),
}

/// Ordered so that a derived `Ord` matches the frozen use-site tag order.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum DocxNamespaceUseV1 {
    ElementName,
    AttributeName,
    McIgnorable,
    QNameAttribute { expanded_name: String },
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct DocxNamespaceDependencyV1 {
    pub prefix: DocxNamespacePrefixV1,
    pub namespace_uri: String,
    pub use_site: DocxNamespaceUseV1,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxTargetContainerV1 {
    pub container_id: String,
    pub node_path: String,
    pub kind: DocxTargetContainerKindV1,
    pub movement: DocxTargetContainerMovementV1,
    pub relationship_id: Option<String>,
    pub source_parent: DocxTargetContainerParentV1,
    pub movement_zone_id: String,
    pub open_payload_sha256: String,
    pub close_payload_sha256: String,
    pub fixed_prefix_payload_sha256: String,
    pub namespace_dependencies: Vec<DocxNamespaceDependencyV1>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxTargetTextTemplateV1 {
    pub span_id: String,
    pub source_run_id: String,
    pub shell_payload_sha256: String,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxTargetTextIntervalV1 {
    pub interval_id: String,
    pub source_run_id: String,
    pub movement_zone_id: String,
    pub left_boundary: Option<DocxTargetBoundaryIdV1>,
    pub right_boundary: Option<DocxTargetBoundaryIdV1>,
    pub source_span_ids: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocxTargetOpaquePlacementV1 {
    RunContent,
    MovablePointCode,
    ParagraphContent,
    FixedSourcePosition,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxTargetOpaqueV1 {
    pub code_id: String,
    pub kind: DocxOpaqueKindV1,
    pub payload_sha256: String,
    pub placement: DocxTargetOpaquePlacementV1,
    pub source_parent_id: Option<String>,
    pub movement_zone_id: Option<String>,
    pub carrier_run_id: Option<String>,
    pub carrier_shell_payload_sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocxTargetAnchorRoleV1 {
    Singleton,
    Start(String),
    End(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxTargetAnchorV1 {
    pub anchor_id: String,
    pub node_path: String,
    pub kind: String,
    pub role: DocxTargetAnchorRoleV1,
    pub source_parent_id: Option<String>,
    pub payload_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocxTargetFixedLocationV1 {
    Node {
        node_path: String,
    },
    Range {
        start_boundary_path: String,
        end_boundary_path: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxTargetFixedOccurrenceV1 {
    pub occurrence_id: String,
    pub source_parent_id: Option<String>,
    pub location: DocxTargetFixedLocationV1,
    pub payload_sha256: String,
    pub source_left_neighbor_id: Option<String>,
    pub source_right_neighbor_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocxTargetMovementZoneParentV1 {
    Paragraph,
    FixedSemanticContainer(String),
    Run(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxTargetMovementZoneV1 {
    pub movement_zone_id: String,
    pub source_parent: DocxTargetMovementZoneParentV1,
    pub left_boundary: Option<DocxTargetBoundaryIdV1>,
    pub right_boundary: Option<DocxTargetBoundaryIdV1>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocxTargetCapabilityV1 {
    Editable,
    LockedVisibleOpaque {
        codes: Vec<(String, DocxOpaqueKindV1)>,
    },
    InvalidAnchorTopology {
        canonical_code: String,
    },
    InvalidFixedOccurrenceTopology {
        canonical_code: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocxTargetNodeV1 {
    Container {
        container_id: String,
        kind: DocxTargetContainerKindV1,
        children: Vec<DocxTargetNodeV1>,
    },
    Text {
        destination_run_id: String,
        destination_text_interval_id: String,
        text: String,
    },
    OpaqueCode {
        code_id: String,
        kind: DocxOpaqueKindV1,
    },
    FixedAnchor {
        anchor_id: String,
        role: DocxTargetAnchorRoleV1,
    },
    FixedOccurrence {
        occurrence_id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocxSourceTargetNodeV1 {
    Container {
        container_id: String,
        children: Vec<DocxSourceTargetNodeV1>,
    },
    TextTemplate {
        span_id: String,
    },
    Opaque {
        code_id: String,
    },
    Anchor {
        anchor_id: String,
    },
    FixedOccurrence {
        occurrence_id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocxTargetDraftNodeV1 {
    Container {
        container_id: String,
        children: Vec<DocxTargetDraftNodeV1>,
    },
    Text {
        destination_run_id: String,
        destination_text_interval_id: String,
        text: String,
    },
    OpaqueCode {
        code_id: String,
    },
    FixedAnchor {
        anchor_id: String,
    },
    FixedOccurrence {
        occurrence_id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxTargetGraphDraftV1 {
    pub roots: Vec<DocxTargetDraftNodeV1>,
}

/// Explicit typed target state. The engine never sniffs a string; the only
/// way in from the database pair is [`DocxTargetStateV1::from_pair`], whose
/// rule is the frozen one: `target_present = false` requires empty bytes,
/// and the empty string is the sole spelling of present-empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocxTargetStateV1 {
    Absent,
    PresentEmpty,
    PresentGraph(String),
}

impl DocxTargetStateV1 {
    pub fn from_pair(target: &str, target_present: bool) -> Result<Self, DocxTargetError> {
        match (target_present, target.is_empty()) {
            (false, true) => Ok(Self::Absent),
            (false, false) => Err(DocxTargetError::MalformedTargetGraph(
                "absent target carries nonempty bytes".into(),
            )),
            (true, true) => Ok(Self::PresentEmpty),
            (true, false) => Ok(Self::PresentGraph(target.to_owned())),
        }
    }

    pub fn present(&self) -> bool {
        !matches!(self, Self::Absent)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocxTargetIntentV1 {
    Unset,
    Clear,
    Graph(DocxTargetGraphDraftV1),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocxPlainTextPlacementV1 {
    OnlyWritableTextInterval,
    ExactTextInterval { interval_id: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxTargetAuthoringContextV1 {
    pub segment_id: Uuid,
    pub expected_segment_revision: i64,
    pub document_epoch: Uuid,
    pub source_graph_sha256: String,
    pub target_skeleton_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalDocxTargetStateV1 {
    pub target: String,
    pub target_present: bool,
    pub plain_text: String,
    pub target_graph_sha256: String,
}

/// The authoritative database pair for one segment, as given to the
/// engine. Only [`DocxTargetStateV1::from_pair`] interprets it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetState {
    pub target: String,
    pub target_present: bool,
}

/// Typed content projection. The pure engine only ever produces
/// `DocxInline`; `PlainText` exists for the format-binding dispatch that the
/// persistence slice owns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetContentProjection {
    PlainText {
        present: bool,
        text: String,
    },
    DocxInline {
        present: bool,
        plain_text: String,
        nodes: Vec<DocxTargetNodeV1>,
        target_graph_sha256: String,
    },
}

/// Canonical fragment bytes: the only durable spelling of a target graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalDocxTargetFragmentV1(String);

impl CanonicalDocxTargetFragmentV1 {
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn into_string(self) -> String {
        self.0
    }
}

/// A decoded, fully validated target graph. Private constructor.
#[derive(Debug, Clone)]
pub struct VerifiedDocxTargetGraphV1 {
    canonical: String,
    nodes: Vec<DocxTargetNodeV1>,
    plain_text: String,
}

impl VerifiedDocxTargetGraphV1 {
    pub fn canonical(&self) -> &str {
        &self.canonical
    }
    pub fn nodes(&self) -> &[DocxTargetNodeV1] {
        &self.nodes
    }
    pub fn plain_text(&self) -> &str {
        &self.plain_text
    }
}

/// In-scope namespace bindings: `None` is the default namespace and an
/// empty URI means "no namespace".
pub(crate) type NamespaceScope = BTreeMap<Option<String>, String>;

/// Immutable raw bytes copied verbatim into an output, with the namespace
/// dependencies the copy needs at its destination.
#[derive(Debug, Clone)]
pub(crate) struct RawPayload {
    bytes: Vec<u8>,
    dependencies: Vec<DocxNamespaceDependencyV1>,
    /// True when an unclassified namespace-sensitive attribute value was
    /// seen; such bytes may only be emitted into their exact source scope.
    scope_locked: bool,
    source_scope: NamespaceScope,
}

#[derive(Debug, Clone)]
pub(crate) struct ContainerTemplate {
    open: Vec<u8>,
    close: Vec<u8>,
    fixed_prefix: Vec<u8>,
    content_open: Vec<u8>,
    content_close: Vec<u8>,
    local_namespaces: NamespaceScope,
    source_scope: NamespaceScope,
    scope_locked: bool,
}

/// One Run's verified `w:t` shell used for every target text chunk.
#[derive(Debug, Clone)]
pub(crate) struct RunShell {
    qname: String,
    writable: bool,
}

#[derive(Debug, Clone)]
pub struct VerifiedDocxTargetSkeletonV1 {
    pub part_uri: String,
    pub paragraph_path: String,
    pub source_graph_sha256: String,
    pub target_skeleton_sha256: String,
    pub containers: Vec<DocxTargetContainerV1>,
    pub text_templates: Vec<DocxTargetTextTemplateV1>,
    pub text_intervals: Vec<DocxTargetTextIntervalV1>,
    pub opaque_codes: Vec<DocxTargetOpaqueV1>,
    pub fixed_anchors: Vec<DocxTargetAnchorV1>,
    pub fixed_occurrences: Vec<DocxTargetFixedOccurrenceV1>,
    pub movement_zones: Vec<DocxTargetMovementZoneV1>,
    pub source_tree: Vec<DocxSourceTargetNodeV1>,
    pub capability: DocxTargetCapabilityV1,
    source_nodes: Vec<DocxTargetNodeV1>,
    source_canonical: String,
    source_relationship_ids: Vec<String>,
    paragraph_range: Range<usize>,
    paragraph_open: Vec<u8>,
    paragraph_close: Vec<u8>,
    paragraph_fixed_prefix: Vec<u8>,
    paragraph_scope: NamespaceScope,
    container_templates: HashMap<String, ContainerTemplate>,
    run_shells: HashMap<String, RunShell>,
    opaque_payloads: HashMap<String, RawPayload>,
    anchor_payloads: HashMap<String, RawPayload>,
    fixed_payloads: HashMap<String, RawPayload>,
    package_sha256: String,
}

impl VerifiedDocxTargetSkeletonV1 {
    /// Engine-derived canonical source arrangement, used as the no-op
    /// comparison oracle. It is not a stored target.
    pub fn source_nodes(&self) -> &[DocxTargetNodeV1] {
        &self.source_nodes
    }
    pub fn source_canonical(&self) -> &str {
        &self.source_canonical
    }
    pub fn package_sha256(&self) -> &str {
        &self.package_sha256
    }
    /// Intervals whose Run has a compatible verified text shell and whose
    /// unit is editable.
    pub fn writable_text_intervals(&self) -> Vec<&DocxTargetTextIntervalV1> {
        if self.capability != DocxTargetCapabilityV1::Editable {
            return Vec::new();
        }
        self.text_intervals
            .iter()
            .filter(|interval| {
                self.run_shells
                    .get(&interval.source_run_id)
                    .is_some_and(|shell| shell.writable)
            })
            .collect()
    }
    pub fn container(&self, container_id: &str) -> Option<&DocxTargetContainerV1> {
        self.containers
            .iter()
            .find(|item| item.container_id == container_id)
    }
    pub fn opaque(&self, code_id: &str) -> Option<&DocxTargetOpaqueV1> {
        self.opaque_codes
            .iter()
            .find(|item| item.code_id == code_id)
    }
    pub fn anchor(&self, anchor_id: &str) -> Option<&DocxTargetAnchorV1> {
        self.fixed_anchors
            .iter()
            .find(|item| item.anchor_id == anchor_id)
    }
    pub fn fixed_occurrence(&self, occurrence_id: &str) -> Option<&DocxTargetFixedOccurrenceV1> {
        self.fixed_occurrences
            .iter()
            .find(|item| item.occurrence_id == occurrence_id)
    }
}

#[derive(Debug, Clone)]
pub struct VerifiedDocxTargetSkeletonSetV1 {
    package_sha256: String,
    units: Vec<VerifiedDocxTargetSkeletonV1>,
}

impl VerifiedDocxTargetSkeletonSetV1 {
    pub fn package_sha256(&self) -> &str {
        &self.package_sha256
    }
    pub fn units(&self) -> &[VerifiedDocxTargetSkeletonV1] {
        &self.units
    }
    /// Resolve a unit by its structural evidence. The persistence slice will
    /// decode a `housecat:docx-unit` binding to exactly this pair.
    pub fn unit(
        &self,
        part_uri: &str,
        paragraph_path: &str,
    ) -> Result<&VerifiedDocxTargetSkeletonV1, DocxTargetError> {
        self.units
            .iter()
            .find(|unit| unit.part_uri == part_uri && unit.paragraph_path == paragraph_path)
            .ok_or(DocxTargetError::WrongUnit)
    }
}

/// One segment's authoritative target pair as snapshotted for a
/// complete-file export, with the unit binding evidence that the
/// persistence slice's `VerifiedDocxSourceCoverageV1` will supply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxSegmentTargetSnapshotV1 {
    pub segment_id: Uuid,
    /// Ordinal in manifest order; must agree with the unit's position.
    pub segment_index: usize,
    pub segment_revision: i64,
    pub target: String,
    pub target_present: bool,
    pub part_uri: String,
    pub paragraph_path: String,
    pub source_graph_sha256: String,
    pub target_skeleton_sha256: String,
}

#[derive(Debug, Clone)]
pub(crate) struct VerifiedTargetUnit {
    skeleton_index: usize,
    segment_id: Uuid,
    segment_revision: i64,
    state: DocxTargetStateV1,
    graph: Option<VerifiedDocxTargetGraphV1>,
    target_graph_sha256: String,
}

/// Complete verified target coverage for one immutable package. Private
/// fields: it cannot be built from a subset of units or from raw strings.
#[derive(Debug, Clone)]
pub struct VerifiedDocxTargetCoverageV1 {
    package_sha256: String,
    document_epoch: Uuid,
    units: Vec<VerifiedTargetUnit>,
}

impl VerifiedDocxTargetCoverageV1 {
    pub fn document_epoch(&self) -> Uuid {
        self.document_epoch
    }
    /// Verified states in manifest order.
    pub fn states(&self) -> Vec<(Uuid, &DocxTargetStateV1)> {
        self.units
            .iter()
            .map(|unit| (unit.segment_id, &unit.state))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxTargetUnitWitnessV1 {
    pub segment_id: Uuid,
    pub segment_revision: i64,
    pub target_graph_sha256: String,
}

/// Export lease witness. The pure engine has no database, so this token
/// only binds package identity and document epoch; the persistence slice
/// must replace `unguarded` with a real file-scoped lease before any adapter
/// can reach `prepare_docx_export_v1`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxExportLease {
    package_sha256: String,
    document_epoch: Uuid,
}

impl DocxExportLease {
    pub fn unguarded(package_sha256: &str, document_epoch: Uuid) -> Self {
        Self {
            package_sha256: package_sha256.to_owned(),
            document_epoch,
        }
    }
    pub fn package_sha256(&self) -> &str {
        &self.package_sha256
    }
    pub fn document_epoch(&self) -> Uuid {
        self.document_epoch
    }
}

/// Verified write plan. Private fields: it can only come from verified
/// coverage under a lease, never from strings or a subset of units.
#[derive(Debug, Clone)]
pub struct VerifiedDocxWritePlanV1 {
    package_sha256: String,
    document_epoch: Uuid,
    changed: Vec<(usize, VerifiedDocxTargetGraphV1)>,
    witnesses: Vec<DocxTargetUnitWitnessV1>,
}

/// A rendered, revalidated package staged beside its destination.
#[derive(Debug, Clone)]
pub struct DocxStagedOutputV1 {
    package_sha256: String,
    document_epoch: Uuid,
    staged_path: std::path::PathBuf,
    output_package_sha256: String,
    byte_length: u64,
    changed_paragraph_count: usize,
    witnesses: Vec<DocxTargetUnitWitnessV1>,
}

impl DocxStagedOutputV1 {
    pub fn staged_path(&self) -> &std::path::Path {
        &self.staged_path
    }
    pub fn output_package_sha256(&self) -> &str {
        &self.output_package_sha256
    }
}

/// Receipt for a published export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxExportReceiptV1 {
    pub document_epoch: Uuid,
    pub source_package_sha256: String,
    pub output_package_sha256: String,
    pub byte_length: u64,
    pub changed_paragraph_count: usize,
    pub changed: bool,
    pub witnesses: Vec<DocxTargetUnitWitnessV1>,
}

impl DocxPreservedDocument {
    /// Derive every unit's verified target skeleton from the immutable
    /// package. Nothing here is cached or persisted.
    pub fn target_skeletons_v1(&self) -> Result<VerifiedDocxTargetSkeletonSetV1, DocxTargetError> {
        skeleton::build_skeleton_set(self)
    }
}

/// Verify one snapshot per source-bound unit against the immutable package.
/// The skeleton set stands in for the persistence slice's
/// `VerifiedDocxSourceCoverageV1` source witness.
pub fn verify_docx_target_coverage_v1(
    document: &DocxPreservedDocument,
    skeletons: &VerifiedDocxTargetSkeletonSetV1,
    document_epoch: Uuid,
    snapshots: &[DocxSegmentTargetSnapshotV1],
    limits: DocxTargetCodecLimitsV1,
) -> Result<VerifiedDocxTargetCoverageV1, DocxTargetError> {
    writer::verify_target_coverage(document, skeletons, document_epoch, snapshots, limits)
}

/// Turn verified coverage into a private write plan under a lease.
pub fn prepare_docx_export_v1(
    lease: &DocxExportLease,
    source: &VerifiedDocxTargetSkeletonSetV1,
    targets: VerifiedDocxTargetCoverageV1,
) -> Result<VerifiedDocxWritePlanV1, DocxTargetError> {
    writer::prepare_export(lease, source, targets)
}

/// Render the plan to `staged_destination`, then reopen and revalidate it.
pub fn render_docx_export_v1(
    document: &DocxPreservedDocument,
    skeletons: &VerifiedDocxTargetSkeletonSetV1,
    plan: &VerifiedDocxWritePlanV1,
    staged_destination: &std::path::Path,
) -> Result<DocxStagedOutputV1, DocxTargetError> {
    writer::render_export(document, skeletons, plan, staged_destination)
}

/// Revalidate the staged bytes and replace `destination` atomically. Any
/// failure leaves an existing destination untouched.
pub fn publish_docx_export_v1(
    lease: &DocxExportLease,
    document: &DocxPreservedDocument,
    skeletons: &VerifiedDocxTargetSkeletonSetV1,
    staged: DocxStagedOutputV1,
    destination: &std::path::Path,
) -> Result<DocxExportReceiptV1, DocxTargetError> {
    writer::publish_export(lease, document, skeletons, staged, destination)
}
