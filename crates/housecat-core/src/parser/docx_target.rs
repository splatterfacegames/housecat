//! Pure preserved-DOCX target graph, authoring, coverage, and write engine.
//!
//! The module is a child of `docx_preserved`, so verified values can retain
//! private immutable XML/package ranges without exposing them as a second
//! target authority.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fmt;
use std::io::{Cursor, Write};
use std::ops::Range;
use std::path::Path;

use quick_xml::events::Event;
use quick_xml::reader::Reader;
use roxmltree::{Document, Node, ParsingOptions};
use uuid::Uuid;
use zip::{ZipArchive, ZipWriter};

use super::{
    append_lp, invalid, is_valid_xml_text, needs_xml_space_preserve, open_self_closing_tag,
    publish_atomically, replacement_xml, set_xml_space_preserve, sha256, text_part_order,
    DocxOpaqueKindV1, DocxParagraphItemV1, DocxParagraphManifestV1, DocxPreservedDocument,
    DocxTextSpan, ParserError, WORD_NS,
};

const REL_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const MC_NS: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";
const XMLNS_NS: &str = "http://www.w3.org/2000/xmlns/";
const XSI_NS: &str = "http://www.w3.org/2001/XMLSchema-instance";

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
    UnsupportedMovement(String),
    UnsupportedPointCodeCarrier(String),
    UnsupportedVisibleOpaque(String),
    UnsupportedFixedOccurrenceTopology(String),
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
            Self::UnsupportedMovement(value) => {
                write!(formatter, "unsupported DOCX target movement: {value}")
            }
            Self::UnsupportedPointCodeCarrier(value) => {
                write!(formatter, "unsupported DOCX point-code carrier: {value}")
            }
            Self::UnsupportedVisibleOpaque(value) => {
                write!(formatter, "unexposed visible DOCX content: {value}")
            }
            Self::UnsupportedFixedOccurrenceTopology(value) => {
                write!(formatter, "unsupported fixed DOCX occurrence: {value}")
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocxTargetCodecLimitsV1 {
    pub max_fragment_bytes: u64,
    pub max_nodes: u64,
    pub max_depth: u32,
    pub max_decoded_text_bytes: u64,
}

impl Default for DocxTargetCodecLimitsV1 {
    fn default() -> Self {
        Self {
            max_fragment_bytes: 16 * 1024 * 1024,
            max_nodes: 1_000_000,
            max_depth: 512,
            max_decoded_text_bytes: 64 * 1024 * 1024,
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
    fn digest_tag(self) -> u8 {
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

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum DocxNamespacePrefixV1 {
    Default,
    Named(String),
}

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocxTargetStateV1 {
    Absent,
    PresentEmpty,
    PresentGraph(String),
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
pub struct DocxCanonicalTargetStateV1 {
    pub target: String,
    pub target_present: bool,
    pub plain_text: String,
    pub target_graph_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxTargetContentProjectionV1 {
    pub present: bool,
    pub plain_text: String,
    pub nodes: Vec<DocxTargetNodeV1>,
    pub target_graph_sha256: String,
}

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

/// Byte ranges for every element of a strictly parsed XML part.
///
/// `roxmltree` is compiled without its `positions` feature, so element byte
/// ranges are derived from a second bounded `quick_xml` scan over the same
/// UTF-8 bytes and matched to `roxmltree` nodes by document order.
#[derive(Debug)]
struct ElementIndex {
    by_node: HashMap<roxmltree::NodeId, usize>,
    elements: Vec<IndexedElement>,
}

#[derive(Debug, Clone)]
struct IndexedElement {
    range: Range<usize>,
    open_end: usize,
    self_closing: bool,
    qname: String,
    attributes: Vec<RawAttribute>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RawAttribute {
    qname: String,
    value: String,
}

impl ElementIndex {
    fn build(document: &Document<'_>, text: &str) -> Result<Self, DocxTargetError> {
        let mut reader = Reader::from_str(text);
        reader.config_mut().trim_text(false);
        let mut elements: Vec<IndexedElement> = Vec::new();
        let mut open: Vec<usize> = Vec::new();
        loop {
            let start = reader.buffer_position() as usize;
            let event = reader.read_event().map_err(|error| {
                DocxTargetError::SourceCoverageMismatch(format!(
                    "element index scan failed at byte {start}: {error}"
                ))
            })?;
            let end = reader.buffer_position() as usize;
            match event {
                Event::Start(element) => {
                    elements.push(IndexedElement {
                        range: start..end,
                        open_end: end,
                        self_closing: false,
                        qname: String::from_utf8_lossy(element.name().as_ref()).into_owned(),
                        attributes: raw_attributes(&element)?,
                    });
                    open.push(elements.len() - 1);
                }
                Event::Empty(element) => {
                    elements.push(IndexedElement {
                        range: start..end,
                        open_end: end,
                        self_closing: true,
                        qname: String::from_utf8_lossy(element.name().as_ref()).into_owned(),
                        attributes: raw_attributes(&element)?,
                    });
                }
                Event::End(_) => {
                    let index = open.pop().ok_or_else(|| {
                        DocxTargetError::SourceCoverageMismatch(
                            "element index scan saw an unbalanced end tag".into(),
                        )
                    })?;
                    elements[index].range.end = end;
                }
                Event::Eof => break,
                _ => {}
            }
        }
        if !open.is_empty() {
            return Err(DocxTargetError::SourceCoverageMismatch(
                "element index scan ended with open elements".into(),
            ));
        }
        let mut by_node = HashMap::with_capacity(elements.len());
        let mut count = 0usize;
        for (index, node) in document.descendants().filter(Node::is_element).enumerate() {
            let indexed = elements.get(index).ok_or_else(|| {
                DocxTargetError::SourceCoverageMismatch(
                    "element index has fewer elements than the XML tree".into(),
                )
            })?;
            let local = indexed
                .qname
                .rsplit_once(':')
                .map_or(indexed.qname.as_str(), |(_, local)| local);
            if local != node.tag_name().name() {
                return Err(DocxTargetError::SourceCoverageMismatch(format!(
                    "element index misaligned at {}",
                    expanded_path(node)
                )));
            }
            by_node.insert(node.id(), index);
            count += 1;
        }
        if count != elements.len() {
            return Err(DocxTargetError::SourceCoverageMismatch(
                "element index has more elements than the XML tree".into(),
            ));
        }
        Ok(Self { by_node, elements })
    }

    fn get(&self, node: Node<'_, '_>) -> Result<&IndexedElement, DocxTargetError> {
        self.by_node
            .get(&node.id())
            .and_then(|index| self.elements.get(*index))
            .ok_or_else(|| {
                DocxTargetError::SourceCoverageMismatch(format!(
                    "element {} is not indexed",
                    expanded_path(node)
                ))
            })
    }

    fn range(&self, node: Node<'_, '_>) -> Result<Range<usize>, DocxTargetError> {
        Ok(self.get(node)?.range.clone())
    }
}

fn raw_attributes(
    element: &quick_xml::events::BytesStart<'_>,
) -> Result<Vec<RawAttribute>, DocxTargetError> {
    let mut attributes = Vec::new();
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|error| {
            DocxTargetError::SourceCoverageMismatch(format!("attribute scan failed: {error}"))
        })?;
        let value = attribute.unescape_value().map_err(|error| {
            DocxTargetError::SourceCoverageMismatch(format!("attribute decode failed: {error}"))
        })?;
        attributes.push(RawAttribute {
            qname: String::from_utf8_lossy(attribute.key.as_ref()).into_owned(),
            value: value.into_owned(),
        });
    }
    Ok(attributes)
}

#[derive(Debug, Clone)]
struct ContainerTemplate {
    open: Vec<u8>,
    close: Vec<u8>,
    fixed_prefix: Vec<u8>,
    content_open: Vec<u8>,
    content_close: Vec<u8>,
    in_scope_namespaces: BTreeMap<Option<String>, String>,
    local_namespaces: BTreeMap<Option<String>, String>,
}

#[derive(Debug, Clone)]
struct TextShell {
    span: DocxTextSpan,
    start_tag: Vec<u8>,
}

#[derive(Debug, Clone)]
struct RawPayload {
    bytes: Vec<u8>,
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
    pub capability: DocxTargetCapabilityV1,
    pub source_tree: Vec<DocxSourceTargetNodeV1>,
    source_nodes: Vec<DocxTargetNodeV1>,
    source_canonical: String,
    paragraph_range: Range<usize>,
    paragraph_open: Vec<u8>,
    paragraph_close: Vec<u8>,
    paragraph_fixed_prefix: Vec<u8>,
    paragraph_namespaces: BTreeMap<Option<String>, String>,
    container_templates: HashMap<String, ContainerTemplate>,
    text_shells: HashMap<String, TextShell>,
    opaque_payloads: HashMap<String, RawPayload>,
    anchor_payloads: HashMap<String, RawPayload>,
    fixed_payloads: HashMap<String, RawPayload>,
    zone_order: HashMap<String, usize>,
    package_sha256: String,
}

impl VerifiedDocxTargetSkeletonV1 {
    pub fn source_nodes(&self) -> &[DocxTargetNodeV1] {
        &self.source_nodes
    }
    pub fn source_canonical(&self) -> &str {
        &self.source_canonical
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
    pub fn unit(
        &self,
        part_uri: &str,
        paragraph_path: &str,
    ) -> Result<&VerifiedDocxTargetSkeletonV1, DocxTargetError> {
        self.units
            .iter()
            .find(|unit| unit.part_uri == part_uri && unit.paragraph_path == paragraph_path)
            .ok_or_else(|| {
                DocxTargetError::SourceCoverageMismatch(format!(
                    "unknown DOCX unit {part_uri} {paragraph_path}"
                ))
            })
    }
}

#[derive(Debug, Clone)]
pub struct DocxTargetUnitSnapshotV1 {
    pub part_uri: String,
    pub paragraph_path: String,
    pub source_graph_sha256: String,
    pub target_skeleton_sha256: String,
    pub state: DocxTargetStateV1,
}

#[derive(Debug, Clone)]
struct VerifiedTargetUnit {
    skeleton_index: usize,
    state: DocxTargetStateV1,
    graph: Option<VerifiedDocxTargetGraphV1>,
}

#[derive(Debug, Clone)]
pub struct VerifiedDocxTargetCoverageV1 {
    package_sha256: String,
    units: Vec<VerifiedTargetUnit>,
}

impl DocxPreservedDocument {
    pub fn target_skeletons_v1(&self) -> Result<VerifiedDocxTargetSkeletonSetV1, DocxTargetError> {
        let mut units = Vec::with_capacity(self.paragraph_manifests_v1.len());
        for manifest in &self.paragraph_manifests_v1 {
            let bytes = self
                .member_payloads
                .get(&manifest.part_uri)
                .ok_or_else(|| {
                    DocxTargetError::SourceCoverageMismatch(format!(
                        "missing immutable DOCX part {}",
                        manifest.part_uri
                    ))
                })?;
            units.push(build_skeleton(self, manifest, bytes)?);
        }
        units.sort_by(|left, right| text_part_order(&left.part_uri, &right.part_uri));
        Ok(VerifiedDocxTargetSkeletonSetV1 {
            package_sha256: self.package_sha256.clone(),
            units,
        })
    }

    pub fn verify_target_coverage_v1(
        &self,
        skeletons: &VerifiedDocxTargetSkeletonSetV1,
        snapshots: &[DocxTargetUnitSnapshotV1],
        limits: DocxTargetCodecLimitsV1,
    ) -> Result<VerifiedDocxTargetCoverageV1, DocxTargetError> {
        if skeletons.package_sha256 != self.package_sha256 {
            return Err(DocxTargetError::SourceCoverageMismatch(
                "target skeleton package digest does not match immutable DOCX".into(),
            ));
        }
        if snapshots.len() != skeletons.units.len() {
            return Err(DocxTargetError::TargetCoverageMismatch(format!(
                "expected {} target units, got {}",
                skeletons.units.len(),
                snapshots.len()
            )));
        }
        let mut seen = HashSet::with_capacity(snapshots.len());
        let mut verified = Vec::with_capacity(snapshots.len());
        for (index, skeleton) in skeletons.units.iter().enumerate() {
            let snapshot = snapshots
                .iter()
                .find(|candidate| {
                    candidate.part_uri == skeleton.part_uri
                        && candidate.paragraph_path == skeleton.paragraph_path
                })
                .ok_or_else(|| {
                    DocxTargetError::TargetCoverageMismatch(format!(
                        "missing target unit {} {}",
                        skeleton.part_uri, skeleton.paragraph_path
                    ))
                })?;
            if !seen.insert((snapshot.part_uri.as_str(), snapshot.paragraph_path.as_str())) {
                return Err(DocxTargetError::TargetCoverageMismatch(
                    "duplicate target unit".into(),
                ));
            }
            if snapshot.source_graph_sha256 != skeleton.source_graph_sha256 {
                return Err(DocxTargetError::StaleSourceGraph);
            }
            if snapshot.target_skeleton_sha256 != skeleton.target_skeleton_sha256 {
                return Err(DocxTargetError::StaleTargetSkeleton);
            }
            let graph = match &snapshot.state {
                DocxTargetStateV1::Absent => None,
                DocxTargetStateV1::PresentEmpty => {
                    require_editable(skeleton)?;
                    Some(clear_graph(skeleton)?)
                }
                DocxTargetStateV1::PresentGraph(fragment) => {
                    require_editable(skeleton)?;
                    Some(decode_docx_target_fragment_v1(
                        skeleton,
                        fragment.as_bytes(),
                        &limits,
                    )?)
                }
            };
            verified.push(VerifiedTargetUnit {
                skeleton_index: index,
                state: snapshot.state.clone(),
                graph,
            });
        }
        Ok(VerifiedDocxTargetCoverageV1 {
            package_sha256: self.package_sha256.clone(),
            units: verified,
        })
    }

    pub fn write_target_document_v1(
        &self,
        destination: &Path,
        skeletons: &VerifiedDocxTargetSkeletonSetV1,
        coverage: &VerifiedDocxTargetCoverageV1,
    ) -> Result<(), DocxTargetError> {
        if skeletons.package_sha256 != self.package_sha256
            || coverage.package_sha256 != self.package_sha256
            || coverage.units.len() != skeletons.units.len()
        {
            return Err(DocxTargetError::TargetCoverageMismatch(
                "DOCX target write witnesses do not match".into(),
            ));
        }
        let all_absent = coverage
            .units
            .iter()
            .all(|unit| matches!(unit.state, DocxTargetStateV1::Absent));
        let bytes = if all_absent {
            self.original_package.clone()
        } else {
            render_package(self, skeletons, coverage)?
        };
        validate_target_output(self, skeletons, coverage, &bytes)?;
        publish_atomically(destination, &bytes, |reopened| {
            validate_target_output(self, skeletons, coverage, reopened)
                .map_err(|error| invalid(error.to_string()))
        })
        .map_err(|error| DocxTargetError::Io(error.to_string()))
    }
}

fn require_editable(skeleton: &VerifiedDocxTargetSkeletonV1) -> Result<(), DocxTargetError> {
    match &skeleton.capability {
        DocxTargetCapabilityV1::Editable => Ok(()),
        DocxTargetCapabilityV1::LockedVisibleOpaque { codes } => {
            Err(DocxTargetError::UnsupportedVisibleOpaque(
                codes
                    .iter()
                    .map(|(id, _)| id.as_str())
                    .collect::<Vec<_>>()
                    .join(","),
            ))
        }
        DocxTargetCapabilityV1::InvalidAnchorTopology { canonical_code } => {
            Err(DocxTargetError::UnsupportedMovement(canonical_code.clone()))
        }
        DocxTargetCapabilityV1::InvalidFixedOccurrenceTopology { canonical_code } => Err(
            DocxTargetError::UnsupportedFixedOccurrenceTopology(canonical_code.clone()),
        ),
    }
}

fn build_skeleton(
    owner: &DocxPreservedDocument,
    manifest: &DocxParagraphManifestV1,
    bytes: &[u8],
) -> Result<VerifiedDocxTargetSkeletonV1, DocxTargetError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|error| DocxTargetError::SourceCoverageMismatch(error.to_string()))?;
    let document = Document::parse_with_options(
        text,
        ParsingOptions {
            allow_dtd: false,
            nodes_limit: owner.limits.max_xml_nodes,
            entity_resolver: None,
        },
    )
    .map_err(|error| DocxTargetError::SourceCoverageMismatch(error.to_string()))?;
    let index = ElementIndex::build(&document, text)?;
    let paragraph = document
        .descendants()
        .filter(Node::is_element)
        .find(|node| expanded_path(*node) == manifest.paragraph_path)
        .ok_or_else(|| {
            DocxTargetError::SourceCoverageMismatch(format!(
                "paragraph {} was not found in {}",
                manifest.paragraph_path, manifest.part_uri
            ))
        })?;
    let (paragraph_open, paragraph_close) = wrapper_bytes(bytes, &index, paragraph)?;
    let paragraph_fixed_prefix = fixed_prefix_bytes(bytes, &index, paragraph)?;
    let source_graph_sha256 = owner
        .source_graph_sha256_v1(manifest)
        .map_err(|error| DocxTargetError::SourceCoverageMismatch(error.to_string()))?;
    let mut builder = SkeletonBuilder {
        package_sha256: owner.package_sha256(),
        part_uri: &manifest.part_uri,
        paragraph_path: &manifest.paragraph_path,
        bytes,
        index: &index,
        spans_by_path: owner
            .spans
            .iter()
            .filter(|span| {
                span.part_uri == manifest.part_uri && span.paragraph_path == manifest.paragraph_path
            })
            .map(|span| (span.node_path.as_str(), span))
            .collect(),
        opaque_by_path: manifest
            .items
            .iter()
            .filter_map(|item| match item {
                DocxParagraphItemV1::OpaqueCode {
                    code_id,
                    node_path,
                    kind,
                    payload_sha256,
                } => Some((
                    node_path.as_str(),
                    (code_id.as_str(), *kind, payload_sha256.as_str()),
                )),
                _ => None,
            })
            .collect(),
        containers: Vec::new(),
        text_templates: Vec::new(),
        text_intervals: Vec::new(),
        opaque_codes: Vec::new(),
        anchors: Vec::new(),
        fixed: Vec::new(),
        zones: Vec::new(),
        container_templates: HashMap::new(),
        text_shells: HashMap::new(),
        opaque_payloads: HashMap::new(),
        anchor_payloads: HashMap::new(),
        fixed_payloads: HashMap::new(),
        locked_visible: Vec::new(),
        invalid_fixed: false,
        zone_order: HashMap::new(),
    };
    let parent_path = manifest.paragraph_path.clone();
    let roots = builder.build_children(paragraph, None, &parent_path)?;
    let source_canonical = encode_nodes_from_catalogs(
        &roots,
        &builder.containers,
        &builder.opaque_codes,
        &builder.anchors,
        &builder.fixed,
    )?;
    let source_tree = source_tree_from_nodes(&roots, &builder.text_templates)?;
    fill_fixed_neighbors(&source_tree, &mut builder.fixed);
    let anchor_error = anchor_catalog_error(&builder.anchors);
    let capability = if let Some(canonical_code) = anchor_error {
        DocxTargetCapabilityV1::InvalidAnchorTopology { canonical_code }
    } else if builder.invalid_fixed {
        DocxTargetCapabilityV1::InvalidFixedOccurrenceTopology {
            canonical_code: "unclassified-source-range".into(),
        }
    } else if !builder.locked_visible.is_empty() {
        DocxTargetCapabilityV1::LockedVisibleOpaque {
            codes: builder.locked_visible.clone(),
        }
    } else {
        DocxTargetCapabilityV1::Editable
    };
    let paragraph_range = index.range(paragraph)?;
    let paragraph_namespaces = namespace_map(paragraph);
    let mut skeleton = VerifiedDocxTargetSkeletonV1 {
        part_uri: manifest.part_uri.clone(),
        paragraph_path: manifest.paragraph_path.clone(),
        source_graph_sha256,
        target_skeleton_sha256: String::new(),
        containers: builder.containers,
        text_templates: builder.text_templates,
        text_intervals: builder.text_intervals,
        opaque_codes: builder.opaque_codes,
        fixed_anchors: builder.anchors,
        fixed_occurrences: builder.fixed,
        movement_zones: builder.zones,
        capability,
        source_tree,
        source_nodes: roots,
        source_canonical,
        paragraph_range,
        paragraph_open,
        paragraph_close,
        paragraph_fixed_prefix,
        paragraph_namespaces,
        container_templates: builder.container_templates,
        text_shells: builder.text_shells,
        opaque_payloads: builder.opaque_payloads,
        anchor_payloads: builder.anchor_payloads,
        fixed_payloads: builder.fixed_payloads,
        zone_order: builder.zone_order,
        package_sha256: owner.package_sha256.clone(),
    };
    skeleton.target_skeleton_sha256 = target_skeleton_digest(&skeleton)?;
    Ok(skeleton)
}

struct SkeletonBuilder<'a> {
    package_sha256: &'a str,
    part_uri: &'a str,
    paragraph_path: &'a str,
    bytes: &'a [u8],
    index: &'a ElementIndex,
    spans_by_path: HashMap<&'a str, &'a DocxTextSpan>,
    opaque_by_path: HashMap<&'a str, (&'a str, DocxOpaqueKindV1, &'a str)>,
    containers: Vec<DocxTargetContainerV1>,
    text_templates: Vec<DocxTargetTextTemplateV1>,
    text_intervals: Vec<DocxTargetTextIntervalV1>,
    opaque_codes: Vec<DocxTargetOpaqueV1>,
    anchors: Vec<DocxTargetAnchorV1>,
    fixed: Vec<DocxTargetFixedOccurrenceV1>,
    zones: Vec<DocxTargetMovementZoneV1>,
    container_templates: HashMap<String, ContainerTemplate>,
    text_shells: HashMap<String, TextShell>,
    opaque_payloads: HashMap<String, RawPayload>,
    anchor_payloads: HashMap<String, RawPayload>,
    fixed_payloads: HashMap<String, RawPayload>,
    locked_visible: Vec<(String, DocxOpaqueKindV1)>,
    invalid_fixed: bool,
    zone_order: HashMap<String, usize>,
}

impl<'a> SkeletonBuilder<'a> {
    fn build_children<'d, 'input>(
        &mut self,
        parent: Node<'d, 'input>,
        parent_id: Option<&str>,
        parent_path: &str,
    ) -> Result<Vec<DocxTargetNodeV1>, DocxTargetError> {
        let elements: Vec<Node<'d, 'input>> = parent.children().filter(Node::is_element).collect();
        let mut boundary_ids = Vec::with_capacity(elements.len());
        for child in &elements {
            boundary_ids.push(self.boundary_for(*child)?);
        }
        let mut nodes = Vec::new();
        for (index, child) in elements.iter().enumerate() {
            if is_fixed_prefix_node(parent, *child) {
                continue;
            }
            let left = boundary_ids[..index].iter().rev().find_map(Clone::clone);
            let right = boundary_ids[index + 1..].iter().find_map(Clone::clone);
            let zone_id = movement_zone_id(
                self.package_sha256,
                self.part_uri,
                self.paragraph_path,
                parent_path,
                left.as_ref(),
                right.as_ref(),
            )?;
            let next_zone = self.zone_order.len();
            if !self.zone_order.contains_key(&zone_id) {
                let source_parent = match parent_id {
                    None => DocxTargetMovementZoneParentV1::Paragraph,
                    Some(id)
                        if self.containers.iter().any(|item| {
                            item.container_id == id && item.kind == DocxTargetContainerKindV1::Run
                        }) =>
                    {
                        DocxTargetMovementZoneParentV1::Run(id.into())
                    }
                    Some(id) => DocxTargetMovementZoneParentV1::FixedSemanticContainer(id.into()),
                };
                self.zones.push(DocxTargetMovementZoneV1 {
                    movement_zone_id: zone_id.clone(),
                    source_parent,
                    left_boundary: left.clone(),
                    right_boundary: right.clone(),
                });
            }
            self.zone_order.entry(zone_id.clone()).or_insert(next_zone);
            if let Some(node) = self.build_element(*child, parent_id, &zone_id)? {
                nodes.push(node);
            }
        }
        annotate_intervals(self, &mut nodes)?;
        Ok(nodes)
    }

    fn boundary_for<'d, 'input>(
        &mut self,
        node: Node<'d, 'input>,
    ) -> Result<Option<DocxTargetBoundaryIdV1>, DocxTargetError> {
        let path = expanded_path(node);
        if let Some((code_id, kind, payload)) = self.opaque_by_path.get(path.as_str()) {
            if !is_movable_point_kind(*kind)
                || sha256(&self.bytes[self.index.range(node)?]) != *payload
            {
                return Ok(Some(DocxTargetBoundaryIdV1::OpaqueCode((*code_id).into())));
            }
            return Ok(None);
        }
        if anchor_description(node).is_some() {
            return Ok(Some(DocxTargetBoundaryIdV1::Anchor(anchor_id(
                self.package_sha256,
                self.part_uri,
                &path,
            )?)));
        }
        if (container_kind(node).is_none() || is_empty_hyperlink(node))
            && !is_text_node(node)
            && !is_fixed_prefix_node(node.parent().unwrap_or(node), node)
        {
            return Ok(Some(DocxTargetBoundaryIdV1::FixedOccurrence(
                fixed_occurrence_id(
                    self.package_sha256,
                    self.part_uri,
                    self.paragraph_path,
                    &expanded_path(node.parent().unwrap_or(node)),
                    &path,
                )?,
            )));
        }
        Ok(None)
    }

    fn build_element<'d, 'input>(
        &mut self,
        node: Node<'d, 'input>,
        parent_id: Option<&str>,
        zone_id: &str,
    ) -> Result<Option<DocxTargetNodeV1>, DocxTargetError> {
        let path = expanded_path(node);
        if let Some(span) = self.spans_by_path.get(path.as_str()) {
            if node.attributes().any(|attribute| {
                attribute.namespace() != Some(XML_NS) || attribute.name() != "space"
            }) {
                self.invalid_fixed = true;
            }
            let run_path = span.run_path.as_ref().ok_or_else(|| {
                DocxTargetError::SourceCoverageMismatch(format!(
                    "text span {} has no Run",
                    span.span_id
                ))
            })?;
            let run_id = container_id(self.package_sha256, self.part_uri, run_path)?;
            let shell = text_shell_bytes(self.bytes, span)?;
            self.text_templates.push(DocxTargetTextTemplateV1 {
                span_id: span.span_id.clone(),
                source_run_id: run_id.clone(),
                shell_payload_sha256: sha256(&shell),
                source: span.source.clone(),
            });
            self.text_shells
                .entry(run_id.clone())
                .or_insert_with(|| TextShell {
                    span: (*span).clone(),
                    start_tag: self.bytes[span.start_tag_range.clone()].to_vec(),
                });
            return Ok(Some(DocxTargetNodeV1::Text {
                destination_run_id: run_id,
                // Kept only until `annotate_intervals` replaces it with the
                // verified interval. It prevents repeated source text from
                // losing its exact span identity during skeleton derivation.
                destination_text_interval_id: span.span_id.clone(),
                text: span.source.clone(),
            }));
        }
        if let Some((code_id, kind, expected_payload)) =
            self.opaque_by_path.get(path.as_str()).copied()
        {
            let raw = self.bytes[self.index.range(node)?].to_vec();
            let exact_node = sha256(&raw) == expected_payload;
            if !exact_node || opaque_has_visible_text(node) {
                self.locked_visible.push((code_id.into(), kind));
            }
            let source_run = nearest_run_path(node)
                .map(|run_path| container_id(self.package_sha256, self.part_uri, &run_path))
                .transpose()?;
            let placement = if is_movable_point_kind(kind)
                && source_run.is_some()
                && exact_node
                && clone_safe_run(node.ancestors().find(|ancestor| is_run(*ancestor)))
            {
                DocxTargetOpaquePlacementV1::MovablePointCode
            } else if source_run.is_some() {
                DocxTargetOpaquePlacementV1::RunContent
            } else {
                DocxTargetOpaquePlacementV1::ParagraphContent
            };
            let movement_zone = if placement == DocxTargetOpaquePlacementV1::MovablePointCode {
                source_run
                    .as_ref()
                    .and_then(|run_id| {
                        self.containers
                            .iter()
                            .find(|item| item.container_id == *run_id)
                            .map(|item| item.movement_zone_id.clone())
                    })
                    .unwrap_or_else(|| zone_id.into())
            } else {
                zone_id.into()
            };
            let carrier_digest = source_run.as_ref().and_then(|run_id| {
                self.container_templates.get(run_id).map(|template| {
                    let mut shell = template.open.clone();
                    shell.extend_from_slice(&template.fixed_prefix);
                    shell.extend_from_slice(&template.close);
                    sha256(&shell)
                })
            });
            self.opaque_codes.push(DocxTargetOpaqueV1 {
                code_id: code_id.into(),
                kind,
                payload_sha256: expected_payload.into(),
                placement,
                source_parent_id: parent_id.map(str::to_owned),
                movement_zone_id: Some(movement_zone),
                carrier_run_id: source_run,
                carrier_shell_payload_sha256: carrier_digest,
            });
            self.opaque_payloads
                .insert(code_id.into(), RawPayload { bytes: raw });
            return Ok(Some(DocxTargetNodeV1::OpaqueCode {
                code_id: code_id.into(),
                kind,
            }));
        }
        if let Some((kind, role)) = anchor_description(node) {
            let id = anchor_id(self.package_sha256, self.part_uri, &path)?;
            let raw = self.bytes[self.index.range(node)?].to_vec();
            self.anchors.push(DocxTargetAnchorV1 {
                anchor_id: id.clone(),
                node_path: path,
                kind,
                role: role.clone(),
                source_parent_id: parent_id.map(str::to_owned),
                payload_sha256: sha256(&raw),
            });
            self.anchor_payloads
                .insert(id.clone(), RawPayload { bytes: raw });
            return Ok(Some(DocxTargetNodeV1::FixedAnchor {
                anchor_id: id,
                role,
            }));
        }
        if is_empty_hyperlink(node) {
            let id = fixed_occurrence_id(
                self.package_sha256,
                self.part_uri,
                self.paragraph_path,
                &expanded_path(node.parent().unwrap_or(node)),
                &path,
            )?;
            let raw = self.bytes[self.index.range(node)?].to_vec();
            self.fixed.push(DocxTargetFixedOccurrenceV1 {
                occurrence_id: id.clone(),
                source_parent_id: parent_id.map(str::to_owned),
                location: DocxTargetFixedLocationV1::Node { node_path: path },
                payload_sha256: sha256(&raw),
                source_left_neighbor_id: None,
                source_right_neighbor_id: None,
            });
            self.fixed_payloads
                .insert(id.clone(), RawPayload { bytes: raw });
            return Ok(Some(DocxTargetNodeV1::FixedOccurrence {
                occurrence_id: id,
            }));
        }
        if let Some(kind) = container_kind(node) {
            let id = container_id(self.package_sha256, self.part_uri, &path)?;
            let (open, close) = wrapper_bytes(self.bytes, self.index, node)?;
            let fixed_prefix = fixed_prefix_bytes(self.bytes, self.index, node)?;
            let movement = if matches!(
                kind,
                DocxTargetContainerKindV1::Run | DocxTargetContainerKindV1::Hyperlink
            ) {
                DocxTargetContainerMovementV1::Reorderable
            } else {
                DocxTargetContainerMovementV1::FixedSemanticBoundary
            };
            let relationship_id = if kind == DocxTargetContainerKindV1::Hyperlink {
                node.attribute((REL_NS, "id")).map(str::to_owned)
            } else {
                None
            };
            let dependencies = namespace_dependencies(node, self.bytes, self.index)?;
            let template = ContainerTemplate {
                open: open.clone(),
                close: close.clone(),
                fixed_prefix: fixed_prefix.clone(),
                content_open: Vec::new(),
                content_close: Vec::new(),
                in_scope_namespaces: namespace_map(node),
                local_namespaces: local_namespace_map(node, self.index)?,
            };
            self.containers.push(DocxTargetContainerV1 {
                container_id: id.clone(),
                node_path: path.clone(),
                kind,
                movement,
                relationship_id,
                source_parent: parent_id.map_or(DocxTargetContainerParentV1::Paragraph, |value| {
                    DocxTargetContainerParentV1::Container(value.into())
                }),
                movement_zone_id: zone_id.into(),
                open_payload_sha256: sha256(&open),
                close_payload_sha256: sha256(&close),
                fixed_prefix_payload_sha256: sha256(&fixed_prefix),
                namespace_dependencies: dependencies,
            });
            self.container_templates.insert(id.clone(), template);
            let content = if kind == DocxTargetContainerKindV1::InlineSdt {
                node.children()
                    .find(|child| child.is_element() && is_word(*child, "sdtContent"))
                    .ok_or_else(|| {
                        DocxTargetError::SourceCoverageMismatch(
                            "inline SDT has no sdtContent".into(),
                        )
                    })?
            } else {
                node
            };
            if content != node {
                let (content_open, content_close) =
                    wrapper_bytes(self.bytes, self.index, content)?;
                let template = self.container_templates.get_mut(&id).unwrap();
                template.content_open = content_open;
                template.content_close = content_close;
            }
            let children = self.build_children(content, Some(&id), &path)?;
            return Ok(Some(DocxTargetNodeV1::Container {
                container_id: id,
                kind,
                children,
            }));
        }
        if is_text_node(node) {
            self.invalid_fixed = true;
            return Ok(None);
        }
        let id = fixed_occurrence_id(
            self.package_sha256,
            self.part_uri,
            self.paragraph_path,
            &expanded_path(node.parent().unwrap_or(node)),
            &path,
        )?;
        let raw = self.bytes[self.index.range(node)?].to_vec();
        self.fixed.push(DocxTargetFixedOccurrenceV1 {
            occurrence_id: id.clone(),
            source_parent_id: parent_id.map(str::to_owned),
            location: DocxTargetFixedLocationV1::Node { node_path: path },
            payload_sha256: sha256(&raw),
            source_left_neighbor_id: None,
            source_right_neighbor_id: None,
        });
        self.fixed_payloads
            .insert(id.clone(), RawPayload { bytes: raw });
        Ok(Some(DocxTargetNodeV1::FixedOccurrence {
            occurrence_id: id,
        }))
    }
}

fn expanded_path(node: Node<'_, '_>) -> String {
    let mut elements: Vec<Node<'_, '_>> = node.ancestors().filter(Node::is_element).collect();
    elements.reverse();
    let mut path = String::new();
    for element in elements {
        let name = expanded_name(element);
        // `prev_siblings()` starts at the node itself, so skip it.
        let ordinal = element
            .prev_siblings()
            .skip(1)
            .filter(Node::is_element)
            .filter(|candidate| expanded_name(*candidate) == name)
            .count();
        path.push('/');
        path.push_str(&name);
        path.push('[');
        path.push_str(&ordinal.to_string());
        path.push(']');
    }
    path
}

fn expanded_name(node: Node<'_, '_>) -> String {
    match node.tag_name().namespace() {
        Some(namespace) => format!("{{{namespace}}}{}", node.tag_name().name()),
        None => node.tag_name().name().to_owned(),
    }
}

fn is_word(node: Node<'_, '_>, local: &str) -> bool {
    node.is_element()
        && node.tag_name().namespace() == Some(std::str::from_utf8(WORD_NS).unwrap())
        && node.tag_name().name() == local
}

fn is_text_node(node: Node<'_, '_>) -> bool {
    is_word(node, "t")
}

fn is_run(node: Node<'_, '_>) -> bool {
    is_word(node, "r")
}

fn is_empty_hyperlink(node: Node<'_, '_>) -> bool {
    is_word(node, "hyperlink") && !node.descendants().any(is_run)
}

fn nearest_run_path(node: Node<'_, '_>) -> Option<String> {
    node.ancestors()
        .find(|candidate| is_run(*candidate))
        .map(expanded_path)
}

fn container_kind(node: Node<'_, '_>) -> Option<DocxTargetContainerKindV1> {
    if node.tag_name().namespace() != Some(std::str::from_utf8(WORD_NS).unwrap()) {
        return None;
    }
    match node.tag_name().name() {
        "hyperlink" => Some(DocxTargetContainerKindV1::Hyperlink),
        "r" => Some(DocxTargetContainerKindV1::Run),
        "sdt" => Some(DocxTargetContainerKindV1::InlineSdt),
        "smartTag" => Some(DocxTargetContainerKindV1::SmartTag),
        "customXml" => Some(DocxTargetContainerKindV1::CustomXml),
        "dir" => Some(DocxTargetContainerKindV1::Direction),
        "bdo" => Some(DocxTargetContainerKindV1::BidiOverride),
        _ => None,
    }
}

fn is_fixed_prefix_node(parent: Node<'_, '_>, child: Node<'_, '_>) -> bool {
    (is_run(parent) && is_word(child, "rPr"))
        || (is_word(parent, "p") && is_word(child, "pPr"))
        || (is_word(parent, "sdt") && matches!(child.tag_name().name(), "sdtPr" | "sdtEndPr"))
        || (is_word(parent, "customXml") && is_word(child, "customXmlPr"))
}

fn anchor_description(node: Node<'_, '_>) -> Option<(String, DocxTargetAnchorRoleV1)> {
    if node.tag_name().namespace() != Some(std::str::from_utf8(WORD_NS).unwrap()) {
        return None;
    }
    let local = node.tag_name().name();
    let id = node
        .attribute((std::str::from_utf8(WORD_NS).unwrap(), "id"))
        .unwrap_or("");
    let pair = |family: &str| format!("{family}:{id}");
    let value = match local {
        "bookmarkStart" => ("bookmark", DocxTargetAnchorRoleV1::Start(pair("bookmark"))),
        "bookmarkEnd" => ("bookmark", DocxTargetAnchorRoleV1::End(pair("bookmark"))),
        "commentRangeStart" => ("comment", DocxTargetAnchorRoleV1::Start(pair("comment"))),
        "commentRangeEnd" => ("comment", DocxTargetAnchorRoleV1::End(pair("comment"))),
        "permStart" => (
            "permission",
            DocxTargetAnchorRoleV1::Start(pair("permission")),
        ),
        "permEnd" => (
            "permission",
            DocxTargetAnchorRoleV1::End(pair("permission")),
        ),
        "moveFromRangeStart" => (
            "move_from",
            DocxTargetAnchorRoleV1::Start(pair("move_from")),
        ),
        "moveFromRangeEnd" => ("move_from", DocxTargetAnchorRoleV1::End(pair("move_from"))),
        "moveToRangeStart" => ("move_to", DocxTargetAnchorRoleV1::Start(pair("move_to"))),
        "moveToRangeEnd" => ("move_to", DocxTargetAnchorRoleV1::End(pair("move_to"))),
        "customXmlInsRangeStart" => (
            "custom_xml_ins",
            DocxTargetAnchorRoleV1::Start(pair("custom_xml_ins")),
        ),
        "customXmlInsRangeEnd" => (
            "custom_xml_ins",
            DocxTargetAnchorRoleV1::End(pair("custom_xml_ins")),
        ),
        "customXmlDelRangeStart" => (
            "custom_xml_del",
            DocxTargetAnchorRoleV1::Start(pair("custom_xml_del")),
        ),
        "customXmlDelRangeEnd" => (
            "custom_xml_del",
            DocxTargetAnchorRoleV1::End(pair("custom_xml_del")),
        ),
        "proofErr" => ("proof_error", DocxTargetAnchorRoleV1::Singleton),
        _ => return None,
    };
    Some((value.0.into(), value.1))
}

fn is_movable_point_kind(kind: DocxOpaqueKindV1) -> bool {
    matches!(
        kind,
        DocxOpaqueKindV1::Tab
            | DocxOpaqueKindV1::PositionalTab
            | DocxOpaqueKindV1::LineBreak
            | DocxOpaqueKindV1::PageBreak
            | DocxOpaqueKindV1::ColumnBreak
            | DocxOpaqueKindV1::CarriageReturn
            | DocxOpaqueKindV1::NoBreakHyphen
            | DocxOpaqueKindV1::SoftHyphen
            | DocxOpaqueKindV1::Symbol
            | DocxOpaqueKindV1::FootnoteReference
            | DocxOpaqueKindV1::FootnoteMarker
            | DocxOpaqueKindV1::EndnoteReference
            | DocxOpaqueKindV1::EndnoteMarker
            | DocxOpaqueKindV1::CommentReference
            | DocxOpaqueKindV1::FootnoteSeparator
            | DocxOpaqueKindV1::FootnoteContinuationSeparator
            | DocxOpaqueKindV1::RenderedPageBreak
    )
}

fn opaque_has_visible_text(node: Node<'_, '_>) -> bool {
    matches!(
        node.tag_name().name(),
        "fldSimple" | "ins" | "moveTo" | "del" | "moveFrom"
    ) || node.descendants().any(|descendant| {
        descendant.is_element()
            && matches!(descendant.tag_name().name(), "t" | "delText")
            && descendant.text().is_some_and(|text| !text.is_empty())
    })
}

fn clone_safe_run(run: Option<Node<'_, '_>>) -> bool {
    let Some(run) = run else {
        return false;
    };
    run.attributes().all(|attribute| {
        let local = attribute.name();
        !matches!(local, "id" | "paraId" | "textId")
    }) && !run
        .children()
        .filter(Node::is_element)
        .any(|child| anchor_description(child).is_some())
}

fn wrapper_bytes(
    bytes: &[u8],
    index: &ElementIndex,
    node: Node<'_, '_>,
) -> Result<(Vec<u8>, Vec<u8>), DocxTargetError> {
    let indexed = index.get(node)?;
    let range = indexed.range.clone();
    if indexed.self_closing {
        let open = bytes[range.clone()].to_vec();
        return Ok((open, format!("</{}>", indexed.qname).into_bytes()));
    }
    let open_end = indexed.open_end;
    let close_start = bytes[open_end..range.end]
        .windows(2)
        .rposition(|window| window == b"</")
        .map(|offset| open_end + offset)
        .ok_or_else(|| {
            DocxTargetError::SourceCoverageMismatch("container has no close tag".into())
        })?;
    Ok((
        bytes[range.start..open_end].to_vec(),
        bytes[close_start..range.end].to_vec(),
    ))
}

fn tag_end(bytes: &[u8], start: usize, end: usize) -> Result<usize, DocxTargetError> {
    let mut quote = None;
    for (offset, byte) in bytes[start..end].iter().copied().enumerate() {
        match (quote, byte) {
            (None, b'\'' | b'"') => quote = Some(byte),
            (Some(active), value) if active == value => quote = None,
            (None, b'>') => return Ok(start + offset + 1),
            _ => {}
        }
    }
    Err(DocxTargetError::SourceCoverageMismatch(
        "unterminated XML start tag".into(),
    ))
}

fn fixed_prefix_bytes(
    bytes: &[u8],
    index: &ElementIndex,
    node: Node<'_, '_>,
) -> Result<Vec<u8>, DocxTargetError> {
    let mut out = Vec::new();
    for child in node
        .children()
        .filter(Node::is_element)
        .filter(|child| is_fixed_prefix_node(node, *child))
    {
        out.extend_from_slice(&bytes[index.range(child)?]);
    }
    Ok(out)
}

fn text_shell_bytes(bytes: &[u8], span: &DocxTextSpan) -> Result<Vec<u8>, DocxTargetError> {
    let mut shell = bytes[span.start_tag_range.clone()].to_vec();
    shell.extend_from_slice(span.end_tag.as_bytes());
    Ok(shell)
}

fn namespace_map(node: Node<'_, '_>) -> BTreeMap<Option<String>, String> {
    node.namespaces()
        .map(|namespace| {
            (
                namespace.name().map(str::to_owned),
                namespace.uri().to_owned(),
            )
        })
        .collect()
}

fn local_namespace_map(
    node: Node<'_, '_>,
    index: &ElementIndex,
) -> Result<BTreeMap<Option<String>, String>, DocxTargetError> {
    let mut map = BTreeMap::new();
    for attribute in &index.get(node)?.attributes {
        if attribute.qname == "xmlns" {
            map.insert(None, attribute.value.clone());
        } else if let Some(prefix) = attribute.qname.strip_prefix("xmlns:") {
            map.insert(Some(prefix.to_owned()), attribute.value.clone());
        }
    }
    Ok(map)
}

fn namespace_dependencies(
    node: Node<'_, '_>,
    bytes: &[u8],
    index: &ElementIndex,
) -> Result<Vec<DocxNamespaceDependencyV1>, DocxTargetError> {
    let raw = String::from_utf8_lossy(&bytes[index.range(node)?]);
    let namespaces = namespace_map(node);
    let mut dependencies = Vec::new();
    for (prefix, uri) in &namespaces {
        let element_used = match prefix {
            Some(prefix) => node
                .descendants()
                .filter(Node::is_element)
                .any(|descendant| raw_element_prefix(descendant, index).as_deref() == Some(prefix)),
            None => node
                .descendants()
                .filter(Node::is_element)
                .any(|descendant| {
                    descendant.tag_name().namespace() == Some(uri.as_str())
                        && raw_element_prefix(descendant, index).is_none()
                }),
        };
        if element_used && uri != XML_NS && uri != XMLNS_NS {
            dependencies.push(DocxNamespaceDependencyV1 {
                prefix: prefix
                    .clone()
                    .map_or(DocxNamespacePrefixV1::Default, DocxNamespacePrefixV1::Named),
                namespace_uri: uri.clone(),
                use_site: DocxNamespaceUseV1::ElementName,
            });
        }
        if let Some(prefix) = prefix {
            if raw.contains(&format!(" {prefix}:")) && uri != XML_NS && uri != XMLNS_NS {
                dependencies.push(DocxNamespaceDependencyV1 {
                    prefix: DocxNamespacePrefixV1::Named(prefix.clone()),
                    namespace_uri: uri.clone(),
                    use_site: DocxNamespaceUseV1::AttributeName,
                });
            }
        }
    }
    for descendant in node.descendants().filter(Node::is_element) {
        if let Some(value) = descendant.attribute((MC_NS, "Ignorable")) {
            for prefix in value.split_ascii_whitespace() {
                let uri = descendant
                    .lookup_namespace_uri(Some(prefix))
                    .ok_or_else(|| {
                        DocxTargetError::NamespaceClosureConflict(format!(
                            "mc:Ignorable prefix {prefix} is unbound"
                        ))
                    })?;
                dependencies.push(DocxNamespaceDependencyV1 {
                    prefix: DocxNamespacePrefixV1::Named(prefix.into()),
                    namespace_uri: uri.into(),
                    use_site: DocxNamespaceUseV1::McIgnorable,
                });
            }
        }
        if let Some(value) = descendant.attribute((XSI_NS, "type")) {
            if let Some((prefix, _)) = value.split_once(':') {
                let uri = descendant
                    .lookup_namespace_uri(Some(prefix))
                    .ok_or_else(|| {
                        DocxTargetError::NamespaceClosureConflict(format!(
                            "QName prefix {prefix} is unbound"
                        ))
                    })?;
                dependencies.push(DocxNamespaceDependencyV1 {
                    prefix: DocxNamespacePrefixV1::Named(prefix.into()),
                    namespace_uri: uri.into(),
                    use_site: DocxNamespaceUseV1::QNameAttribute {
                        expanded_name: format!("{{{XSI_NS}}}type"),
                    },
                });
            }
        }
    }
    dependencies.sort();
    dependencies.dedup();
    Ok(dependencies)
}

fn raw_element_prefix(node: Node<'_, '_>, index: &ElementIndex) -> Option<String> {
    index
        .get(node)
        .ok()?
        .qname
        .split_once(':')
        .map(|(prefix, _)| prefix.to_owned())
}

fn framed_id(
    domain: &[u8],
    package: &str,
    part: &str,
    path: &str,
    prefix: &str,
) -> Result<String, DocxTargetError> {
    let digest = hex::decode(package)
        .map_err(|_| DocxTargetError::SourceCoverageMismatch("invalid package digest".into()))?;
    let mut transcript = Vec::new();
    append_lp(&mut transcript, domain);
    transcript.extend_from_slice(&1u64.to_be_bytes());
    append_lp(&mut transcript, &digest);
    append_lp(&mut transcript, part.as_bytes());
    append_lp(&mut transcript, path.as_bytes());
    Ok(format!("{prefix}{}", sha256(&transcript)))
}

fn container_id(package: &str, part: &str, path: &str) -> Result<String, DocxTargetError> {
    framed_id(
        b"HOUSECAT-DOCX-CONTAINER-ID",
        package,
        part,
        path,
        "docx-container:v1:",
    )
}

fn anchor_id(package: &str, part: &str, path: &str) -> Result<String, DocxTargetError> {
    framed_id(
        b"HOUSECAT-DOCX-ANCHOR-ID",
        package,
        part,
        path,
        "docx-anchor:v1:",
    )
}

fn fixed_occurrence_id(
    package: &str,
    part: &str,
    paragraph: &str,
    parent: &str,
    path: &str,
) -> Result<String, DocxTargetError> {
    let digest = hex::decode(package)
        .map_err(|_| DocxTargetError::SourceCoverageMismatch("invalid package digest".into()))?;
    let mut transcript = Vec::new();
    append_lp(&mut transcript, b"HOUSECAT-DOCX-FIXED-OCCURRENCE-ID");
    transcript.extend_from_slice(&1u64.to_be_bytes());
    append_lp(&mut transcript, &digest);
    append_lp(&mut transcript, part.as_bytes());
    append_lp(&mut transcript, paragraph.as_bytes());
    append_lp(&mut transcript, parent.as_bytes());
    transcript.push(1);
    append_lp(&mut transcript, path.as_bytes());
    Ok(format!("docx-fixed:v1:{}", sha256(&transcript)))
}

fn append_boundary(transcript: &mut Vec<u8>, boundary: Option<&DocxTargetBoundaryIdV1>) {
    match boundary {
        None => transcript.push(0),
        Some(boundary) => {
            transcript.push(1);
            let (kind, id) = match boundary {
                DocxTargetBoundaryIdV1::Anchor(id) => (1, id),
                DocxTargetBoundaryIdV1::OpaqueCode(id) => (2, id),
                DocxTargetBoundaryIdV1::FixedOccurrence(id) => (3, id),
            };
            transcript.push(kind);
            append_lp(transcript, id.as_bytes());
        }
    }
}

fn movement_zone_id(
    package: &str,
    part: &str,
    paragraph: &str,
    parent: &str,
    left: Option<&DocxTargetBoundaryIdV1>,
    right: Option<&DocxTargetBoundaryIdV1>,
) -> Result<String, DocxTargetError> {
    let digest = hex::decode(package)
        .map_err(|_| DocxTargetError::SourceCoverageMismatch("invalid package digest".into()))?;
    let mut transcript = Vec::new();
    append_lp(&mut transcript, b"HOUSECAT-DOCX-MOVEMENT-ZONE");
    transcript.extend_from_slice(&1u64.to_be_bytes());
    append_lp(&mut transcript, &digest);
    append_lp(&mut transcript, part.as_bytes());
    append_lp(&mut transcript, paragraph.as_bytes());
    append_lp(&mut transcript, parent.as_bytes());
    append_boundary(&mut transcript, left);
    append_boundary(&mut transcript, right);
    Ok(format!("docx-zone:v1:{}", sha256(&transcript)))
}

fn text_interval_id(
    package: &str,
    part: &str,
    run_path: &str,
    left: Option<&DocxTargetBoundaryIdV1>,
    right: Option<&DocxTargetBoundaryIdV1>,
) -> Result<String, DocxTargetError> {
    let digest = hex::decode(package)
        .map_err(|_| DocxTargetError::SourceCoverageMismatch("invalid package digest".into()))?;
    let mut transcript = Vec::new();
    append_lp(&mut transcript, b"HOUSECAT-DOCX-TEXT-INTERVAL-ID");
    transcript.extend_from_slice(&1u64.to_be_bytes());
    append_lp(&mut transcript, &digest);
    append_lp(&mut transcript, part.as_bytes());
    append_lp(&mut transcript, run_path.as_bytes());
    append_boundary(&mut transcript, left);
    append_boundary(&mut transcript, right);
    Ok(format!("docx-text-interval:v1:{}", sha256(&transcript)))
}

fn node_boundary(node: &DocxTargetNodeV1) -> Option<DocxTargetBoundaryIdV1> {
    match node {
        DocxTargetNodeV1::OpaqueCode { code_id, .. } => {
            Some(DocxTargetBoundaryIdV1::OpaqueCode(code_id.clone()))
        }
        DocxTargetNodeV1::FixedAnchor { anchor_id, .. } => {
            Some(DocxTargetBoundaryIdV1::Anchor(anchor_id.clone()))
        }
        DocxTargetNodeV1::FixedOccurrence { occurrence_id } => Some(
            DocxTargetBoundaryIdV1::FixedOccurrence(occurrence_id.clone()),
        ),
        _ => None,
    }
}

fn annotate_intervals(
    builder: &mut SkeletonBuilder<'_>,
    nodes: &mut [DocxTargetNodeV1],
) -> Result<(), DocxTargetError> {
    for node in nodes.iter_mut() {
        if let DocxTargetNodeV1::Container {
            container_id,
            kind,
            children,
        } = node
        {
            if *kind == DocxTargetContainerKindV1::Run {
                let run_path = builder
                    .containers
                    .iter()
                    .find(|container| container.container_id == *container_id)
                    .map(|container| container.node_path.clone())
                    .ok_or_else(|| {
                        DocxTargetError::SourceCoverageMismatch("missing Run catalog".into())
                    })?;
                let zone = builder
                    .containers
                    .iter()
                    .find(|container| container.container_id == *container_id)
                    .map(|container| container.movement_zone_id.clone())
                    .unwrap_or_default();
                let boundaries: Vec<Option<DocxTargetBoundaryIdV1>> =
                    children.iter().map(node_boundary).collect();
                let mut catalog: BTreeMap<String, DocxTargetTextIntervalV1> = BTreeMap::new();
                for index in 0..children.len() {
                    if !matches!(children[index], DocxTargetNodeV1::Text { .. }) {
                        continue;
                    }
                    let left = boundaries[..index].iter().rev().find_map(Clone::clone);
                    let right = boundaries[index + 1..].iter().find_map(Clone::clone);
                    let interval = text_interval_id(
                        builder.package_sha256,
                        builder.part_uri,
                        &run_path,
                        left.as_ref(),
                        right.as_ref(),
                    )?;
                    let source_span_id = match &children[index] {
                        DocxTargetNodeV1::Text {
                            destination_text_interval_id,
                            ..
                        } => destination_text_interval_id.clone(),
                        _ => unreachable!(),
                    };
                    if let DocxTargetNodeV1::Text {
                        destination_text_interval_id,
                        ..
                    } = &mut children[index]
                    {
                        *destination_text_interval_id = interval.clone();
                    }
                    let entry =
                        catalog
                            .entry(interval.clone())
                            .or_insert(DocxTargetTextIntervalV1 {
                                interval_id: interval,
                                source_run_id: container_id.clone(),
                                movement_zone_id: zone.clone(),
                                left_boundary: left,
                                right_boundary: right,
                                source_span_ids: Vec::new(),
                            });
                    entry.source_span_ids.push(source_span_id);
                }
                builder.text_intervals.extend(catalog.into_values());
            } else {
                annotate_intervals(builder, children)?;
            }
        }
    }
    Ok(())
}

fn append_digest(transcript: &mut Vec<u8>, value: &str) -> Result<(), DocxTargetError> {
    let raw = hex::decode(value).map_err(|_| {
        DocxTargetError::SourceCoverageMismatch("invalid SHA-256 in DOCX target catalog".into())
    })?;
    if raw.len() != 32 {
        return Err(DocxTargetError::SourceCoverageMismatch(
            "wrong-length SHA-256 in DOCX target catalog".into(),
        ));
    }
    append_lp(transcript, &raw);
    Ok(())
}

fn append_optional(transcript: &mut Vec<u8>, value: Option<&str>) {
    match value {
        None => transcript.push(0),
        Some(value) => {
            transcript.push(1);
            append_lp(transcript, value.as_bytes());
        }
    }
}

fn target_skeleton_digest(
    skeleton: &VerifiedDocxTargetSkeletonV1,
) -> Result<String, DocxTargetError> {
    let mut out = Vec::new();
    append_lp(&mut out, b"HOUSECAT-DOCX-TARGET-SKELETON");
    out.extend_from_slice(&1u64.to_be_bytes());
    append_digest(&mut out, &skeleton.package_sha256)?;
    append_digest(&mut out, &skeleton.source_graph_sha256)?;
    append_lp(&mut out, skeleton.part_uri.as_bytes());
    append_lp(&mut out, skeleton.paragraph_path.as_bytes());
    out.extend_from_slice(&(skeleton.containers.len() as u64).to_be_bytes());
    for item in &skeleton.containers {
        append_lp(&mut out, item.container_id.as_bytes());
        append_lp(&mut out, item.node_path.as_bytes());
        out.push(item.kind.digest_tag());
        out.push(match item.movement {
            DocxTargetContainerMovementV1::Reorderable => 1,
            DocxTargetContainerMovementV1::FixedSemanticBoundary => 2,
        });
        append_optional(&mut out, item.relationship_id.as_deref());
        match &item.source_parent {
            DocxTargetContainerParentV1::Paragraph => {
                out.push(1);
                out.push(0);
            }
            DocxTargetContainerParentV1::Container(id) => {
                out.push(2);
                append_optional(&mut out, Some(id));
            }
        }
        append_lp(&mut out, item.movement_zone_id.as_bytes());
        append_digest(&mut out, &item.open_payload_sha256)?;
        append_digest(&mut out, &item.close_payload_sha256)?;
        append_digest(&mut out, &item.fixed_prefix_payload_sha256)?;
        out.extend_from_slice(&(item.namespace_dependencies.len() as u64).to_be_bytes());
        for dependency in &item.namespace_dependencies {
            match &dependency.prefix {
                DocxNamespacePrefixV1::Default => {
                    out.push(1);
                    out.push(0);
                }
                DocxNamespacePrefixV1::Named(prefix) => {
                    out.push(2);
                    append_optional(&mut out, Some(prefix));
                }
            }
            append_lp(&mut out, dependency.namespace_uri.as_bytes());
            match &dependency.use_site {
                DocxNamespaceUseV1::ElementName => {
                    out.push(1);
                    out.push(0);
                }
                DocxNamespaceUseV1::AttributeName => {
                    out.push(2);
                    out.push(0);
                }
                DocxNamespaceUseV1::McIgnorable => {
                    out.push(3);
                    out.push(0);
                }
                DocxNamespaceUseV1::QNameAttribute { expanded_name } => {
                    out.push(4);
                    append_optional(&mut out, Some(expanded_name));
                }
            }
        }
    }
    out.extend_from_slice(&(skeleton.text_templates.len() as u64).to_be_bytes());
    for item in &skeleton.text_templates {
        append_lp(&mut out, item.span_id.as_bytes());
        append_lp(&mut out, item.source_run_id.as_bytes());
        append_digest(&mut out, &item.shell_payload_sha256)?;
        append_lp(&mut out, item.source.as_bytes());
    }
    out.extend_from_slice(&(skeleton.text_intervals.len() as u64).to_be_bytes());
    for item in &skeleton.text_intervals {
        append_lp(&mut out, item.interval_id.as_bytes());
        append_lp(&mut out, item.source_run_id.as_bytes());
        append_lp(&mut out, item.movement_zone_id.as_bytes());
        append_boundary(&mut out, item.left_boundary.as_ref());
        append_boundary(&mut out, item.right_boundary.as_ref());
        out.extend_from_slice(&(item.source_span_ids.len() as u64).to_be_bytes());
        for id in &item.source_span_ids {
            append_lp(&mut out, id.as_bytes());
        }
    }
    out.extend_from_slice(&(skeleton.opaque_codes.len() as u64).to_be_bytes());
    for item in &skeleton.opaque_codes {
        append_lp(&mut out, item.code_id.as_bytes());
        append_lp(&mut out, item.kind.as_str().as_bytes());
        append_digest(&mut out, &item.payload_sha256)?;
        out.push(match item.placement {
            DocxTargetOpaquePlacementV1::RunContent => 1,
            DocxTargetOpaquePlacementV1::MovablePointCode => 2,
            DocxTargetOpaquePlacementV1::ParagraphContent => 3,
            DocxTargetOpaquePlacementV1::FixedSourcePosition => 4,
        });
        append_optional(&mut out, item.source_parent_id.as_deref());
        append_optional(&mut out, item.movement_zone_id.as_deref());
        append_optional(&mut out, item.carrier_run_id.as_deref());
        match item.carrier_shell_payload_sha256.as_deref() {
            None => out.push(0),
            Some(value) => {
                out.push(1);
                append_digest(&mut out, value)?;
            }
        }
    }
    out.extend_from_slice(&(skeleton.fixed_anchors.len() as u64).to_be_bytes());
    for item in &skeleton.fixed_anchors {
        append_lp(&mut out, item.anchor_id.as_bytes());
        append_lp(&mut out, item.node_path.as_bytes());
        append_lp(&mut out, item.kind.as_bytes());
        match &item.role {
            DocxTargetAnchorRoleV1::Singleton => {
                out.push(1);
                out.push(0);
            }
            DocxTargetAnchorRoleV1::Start(pair) => {
                out.push(2);
                append_optional(&mut out, Some(pair));
            }
            DocxTargetAnchorRoleV1::End(pair) => {
                out.push(3);
                append_optional(&mut out, Some(pair));
            }
        }
        append_optional(&mut out, item.source_parent_id.as_deref());
        append_digest(&mut out, &item.payload_sha256)?;
        out.push(1);
    }
    out.extend_from_slice(&(skeleton.fixed_occurrences.len() as u64).to_be_bytes());
    for item in &skeleton.fixed_occurrences {
        append_lp(&mut out, item.occurrence_id.as_bytes());
        append_optional(&mut out, item.source_parent_id.as_deref());
        match &item.location {
            DocxTargetFixedLocationV1::Node { node_path } => {
                out.push(1);
                append_lp(&mut out, node_path.as_bytes());
                out.push(0);
            }
            DocxTargetFixedLocationV1::Range {
                start_boundary_path,
                end_boundary_path,
            } => {
                out.push(2);
                append_lp(&mut out, start_boundary_path.as_bytes());
                append_optional(&mut out, Some(end_boundary_path));
            }
        }
        append_digest(&mut out, &item.payload_sha256)?;
        append_optional(&mut out, item.source_left_neighbor_id.as_deref());
        append_optional(&mut out, item.source_right_neighbor_id.as_deref());
    }
    out.extend_from_slice(&(skeleton.movement_zones.len() as u64).to_be_bytes());
    for zone in &skeleton.movement_zones {
        append_lp(&mut out, zone.movement_zone_id.as_bytes());
        match &zone.source_parent {
            DocxTargetMovementZoneParentV1::Paragraph => {
                out.push(1);
                out.push(0);
            }
            DocxTargetMovementZoneParentV1::FixedSemanticContainer(id) => {
                out.push(2);
                append_optional(&mut out, Some(id));
            }
            DocxTargetMovementZoneParentV1::Run(id) => {
                out.push(3);
                append_optional(&mut out, Some(id));
            }
        }
        append_boundary(&mut out, zone.left_boundary.as_ref());
        append_boundary(&mut out, zone.right_boundary.as_ref());
    }
    append_source_tree_digest(&mut out, &skeleton.source_tree);
    match &skeleton.capability {
        DocxTargetCapabilityV1::Editable => out.push(1),
        DocxTargetCapabilityV1::LockedVisibleOpaque { codes } => {
            out.push(2);
            out.extend_from_slice(&(codes.len() as u64).to_be_bytes());
            for (id, kind) in codes {
                append_lp(&mut out, id.as_bytes());
                append_lp(&mut out, kind.as_str().as_bytes());
            }
        }
        DocxTargetCapabilityV1::InvalidAnchorTopology { canonical_code } => {
            out.push(3);
            append_lp(&mut out, canonical_code.as_bytes());
        }
        DocxTargetCapabilityV1::InvalidFixedOccurrenceTopology { canonical_code } => {
            out.push(4);
            append_lp(&mut out, canonical_code.as_bytes());
        }
    }
    Ok(sha256(&out))
}

fn append_source_tree_digest(out: &mut Vec<u8>, nodes: &[DocxSourceTargetNodeV1]) {
    out.extend_from_slice(&(nodes.len() as u64).to_be_bytes());
    for node in nodes {
        match node {
            DocxSourceTargetNodeV1::Container {
                container_id,
                children,
            } => {
                out.push(1);
                append_lp(out, container_id.as_bytes());
                append_source_tree_digest(out, children);
            }
            DocxSourceTargetNodeV1::TextTemplate { span_id } => {
                out.push(2);
                append_lp(out, span_id.as_bytes());
            }
            DocxSourceTargetNodeV1::Opaque { code_id } => {
                out.push(3);
                append_lp(out, code_id.as_bytes());
            }
            DocxSourceTargetNodeV1::Anchor { anchor_id } => {
                out.push(4);
                append_lp(out, anchor_id.as_bytes());
            }
            DocxSourceTargetNodeV1::FixedOccurrence { occurrence_id } => {
                out.push(5);
                append_lp(out, occurrence_id.as_bytes());
            }
        }
    }
}

fn source_tree_from_nodes(
    nodes: &[DocxTargetNodeV1],
    templates: &[DocxTargetTextTemplateV1],
) -> Result<Vec<DocxSourceTargetNodeV1>, DocxTargetError> {
    fn convert(
        nodes: &[DocxTargetNodeV1],
        spans: &mut VecDeque<String>,
    ) -> Result<Vec<DocxSourceTargetNodeV1>, DocxTargetError> {
        nodes
            .iter()
            .map(|node| {
                Ok(match node {
                    DocxTargetNodeV1::Container {
                        container_id,
                        children,
                        ..
                    } => DocxSourceTargetNodeV1::Container {
                        container_id: container_id.clone(),
                        children: convert(children, spans)?,
                    },
                    DocxTargetNodeV1::Text { .. } => DocxSourceTargetNodeV1::TextTemplate {
                        span_id: spans.pop_front().ok_or_else(|| {
                            DocxTargetError::SourceCoverageMismatch(
                                "source tree has extra text".into(),
                            )
                        })?,
                    },
                    DocxTargetNodeV1::OpaqueCode { code_id, .. } => {
                        DocxSourceTargetNodeV1::Opaque {
                            code_id: code_id.clone(),
                        }
                    }
                    DocxTargetNodeV1::FixedAnchor { anchor_id, .. } => {
                        DocxSourceTargetNodeV1::Anchor {
                            anchor_id: anchor_id.clone(),
                        }
                    }
                    DocxTargetNodeV1::FixedOccurrence { occurrence_id } => {
                        DocxSourceTargetNodeV1::FixedOccurrence {
                            occurrence_id: occurrence_id.clone(),
                        }
                    }
                })
            })
            .collect()
    }
    let mut spans: VecDeque<String> = templates.iter().map(|item| item.span_id.clone()).collect();
    let result = convert(nodes, &mut spans)?;
    if !spans.is_empty() {
        return Err(DocxTargetError::SourceCoverageMismatch(
            "source tree omits text templates".into(),
        ));
    }
    Ok(result)
}

fn source_tree_identity(node: &DocxSourceTargetNodeV1) -> &str {
    match node {
        DocxSourceTargetNodeV1::Container { container_id, .. } => container_id,
        DocxSourceTargetNodeV1::TextTemplate { span_id } => span_id,
        DocxSourceTargetNodeV1::Opaque { code_id } => code_id,
        DocxSourceTargetNodeV1::Anchor { anchor_id } => anchor_id,
        DocxSourceTargetNodeV1::FixedOccurrence { occurrence_id } => occurrence_id,
    }
}

fn fill_fixed_neighbors(
    nodes: &[DocxSourceTargetNodeV1],
    fixed: &mut [DocxTargetFixedOccurrenceV1],
) {
    for (index, node) in nodes.iter().enumerate() {
        if let DocxSourceTargetNodeV1::FixedOccurrence { occurrence_id } = node {
            if let Some(item) = fixed
                .iter_mut()
                .find(|item| item.occurrence_id == *occurrence_id)
            {
                item.source_left_neighbor_id = index
                    .checked_sub(1)
                    .map(|at| source_tree_identity(&nodes[at]).to_owned());
                item.source_right_neighbor_id = nodes
                    .get(index + 1)
                    .map(|node| source_tree_identity(node).to_owned());
            }
        }
        if let DocxSourceTargetNodeV1::Container { children, .. } = node {
            fill_fixed_neighbors(children, fixed);
        }
    }
}

fn index_of<T>(
    items: &[T],
    mut predicate: impl FnMut(&T) -> bool,
) -> Result<usize, DocxTargetError> {
    items
        .iter()
        .position(|item| predicate(item))
        .map(|index| index + 1)
        .ok_or_else(|| {
            DocxTargetError::SourceCoverageMismatch(
                "source tree references an absent catalog item".into(),
            )
        })
}

fn canonical_escape(value: &str) -> Result<String, DocxTargetError> {
    if !is_valid_xml_text(value) {
        return Err(DocxTargetError::InvalidXmlCharacter);
    }
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#xD;"),
            _ => out.push(ch),
        }
    }
    Ok(out)
}

fn encode_nodes_from_catalogs(
    nodes: &[DocxTargetNodeV1],
    containers: &[DocxTargetContainerV1],
    opaque: &[DocxTargetOpaqueV1],
    anchors: &[DocxTargetAnchorV1],
    fixed: &[DocxTargetFixedOccurrenceV1],
) -> Result<String, DocxTargetError> {
    let mut out = String::new();
    for node in nodes {
        match node {
            DocxTargetNodeV1::Container {
                container_id,
                children,
                ..
            } => {
                let id = index_of(containers, |item| item.container_id == *container_id)?;
                out.push_str(&format!("<c id=\"{id}\">"));
                out.push_str(&encode_nodes_from_catalogs(
                    children, containers, opaque, anchors, fixed,
                )?);
                out.push_str("</c>");
            }
            DocxTargetNodeV1::Text { text, .. } => {
                out.push_str("<t>");
                out.push_str(&canonical_escape(text)?);
                out.push_str("</t>");
            }
            DocxTargetNodeV1::OpaqueCode { code_id, .. } => {
                let id = index_of(opaque, |item| item.code_id == *code_id)?;
                out.push_str(&format!("<x id=\"{id}\"/>"));
            }
            DocxTargetNodeV1::FixedAnchor { anchor_id, .. } => {
                let id = index_of(anchors, |item| item.anchor_id == *anchor_id)?;
                out.push_str(&format!("<a id=\"{id}\"/>"));
            }
            DocxTargetNodeV1::FixedOccurrence { occurrence_id } => {
                let id = index_of(fixed, |item| item.occurrence_id == *occurrence_id)?;
                out.push_str(&format!("<f id=\"{id}\"/>"));
            }
        }
    }
    Ok(out)
}

pub fn encode_docx_target_fragment_v1(graph: &VerifiedDocxTargetGraphV1) -> &str {
    graph.canonical()
}

fn preflight_fragment(
    fragment: &[u8],
    limits: &DocxTargetCodecLimitsV1,
) -> Result<(), DocxTargetError> {
    if fragment.len() as u64 > limits.max_fragment_bytes {
        return Err(DocxTargetError::TargetLimitExceeded("fragment bytes"));
    }
    let text = std::str::from_utf8(fragment)
        .map_err(|error| DocxTargetError::MalformedTargetGraph(error.to_string()))?;
    let wrapped = format!("<hc:target xmlns:hc=\"urn:housecat:docx-target:v1\">{text}</hc:target>");
    let mut reader = Reader::from_str(&wrapped);
    let mut depth = 0u32;
    let mut nodes = 0u64;
    let mut decoded = 0u64;
    loop {
        match reader
            .read_event()
            .map_err(|error| DocxTargetError::MalformedTargetGraph(error.to_string()))?
        {
            Event::Start(_) => {
                depth = depth
                    .checked_add(1)
                    .ok_or(DocxTargetError::TargetLimitExceeded("depth"))?;
                nodes = nodes
                    .checked_add(1)
                    .ok_or(DocxTargetError::TargetLimitExceeded("nodes"))?;
                if depth > limits.max_depth + 1 {
                    return Err(DocxTargetError::TargetLimitExceeded("depth"));
                }
                if nodes > limits.max_nodes + 1 {
                    return Err(DocxTargetError::TargetLimitExceeded("nodes"));
                }
            }
            Event::Empty(_) => {
                nodes = nodes
                    .checked_add(1)
                    .ok_or(DocxTargetError::TargetLimitExceeded("nodes"))?;
                if depth >= limits.max_depth + 1 {
                    return Err(DocxTargetError::TargetLimitExceeded("depth"));
                }
                if nodes > limits.max_nodes + 1 {
                    return Err(DocxTargetError::TargetLimitExceeded("nodes"));
                }
            }
            Event::End(_) => {
                depth = depth.checked_sub(1).ok_or_else(|| {
                    DocxTargetError::MalformedTargetGraph("unbalanced fragment".into())
                })?
            }
            Event::Text(value) => {
                decoded = decoded
                    .checked_add(
                        value
                            .unescape()
                            .map_err(|error| {
                                DocxTargetError::MalformedTargetGraph(error.to_string())
                            })?
                            .len() as u64,
                    )
                    .ok_or(DocxTargetError::TargetLimitExceeded("decoded text"))?;
                if decoded > limits.max_decoded_text_bytes {
                    return Err(DocxTargetError::TargetLimitExceeded("decoded text"));
                }
            }
            Event::DocType(_)
            | Event::PI(_)
            | Event::Comment(_)
            | Event::CData(_)
            | Event::Decl(_) => {
                return Err(DocxTargetError::MalformedTargetGraph(
                    "forbidden XML construct".into(),
                ));
            }
            Event::Eof => break,
        }
    }
    Ok(())
}

pub fn decode_docx_target_fragment_v1(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    fragment: &[u8],
    limits: &DocxTargetCodecLimitsV1,
) -> Result<VerifiedDocxTargetGraphV1, DocxTargetError> {
    require_editable(skeleton)?;
    preflight_fragment(fragment, limits)?;
    let text = std::str::from_utf8(fragment)
        .map_err(|error| DocxTargetError::MalformedTargetGraph(error.to_string()))?;
    let wrapped = format!("<hc:target xmlns:hc=\"urn:housecat:docx-target:v1\">{text}</hc:target>");
    let options = ParsingOptions {
        allow_dtd: false,
        nodes_limit: u32::try_from(limits.max_nodes.saturating_add(1)).unwrap_or(u32::MAX),
        entity_resolver: None,
    };
    let document = Document::parse_with_options(&wrapped, options)
        .map_err(|error| DocxTargetError::MalformedTargetGraph(error.to_string()))?;
    let root = document.root_element();
    if root.tag_name().namespace() != Some("urn:housecat:docx-target:v1")
        || root.tag_name().name() != "target"
    {
        return Err(DocxTargetError::MalformedTargetGraph(
            "invalid synthetic root".into(),
        ));
    }
    let mut nodes = decode_children(skeleton, root, None)?;
    annotate_target_intervals(skeleton, &mut nodes)?;
    verify_graph(skeleton, &nodes)?;
    let canonical = encode_nodes_from_catalogs(
        &nodes,
        &skeleton.containers,
        &skeleton.opaque_codes,
        &skeleton.fixed_anchors,
        &skeleton.fixed_occurrences,
    )?;
    if canonical.as_bytes() != fragment {
        return Err(DocxTargetError::NonCanonicalTargetGraph);
    }
    let plain_text = collect_plain_text(&nodes);
    Ok(VerifiedDocxTargetGraphV1 {
        canonical,
        nodes,
        plain_text,
    })
}

fn exact_id(node: Node<'_, '_>) -> Result<usize, DocxTargetError> {
    if node.attributes().len() != 1 {
        return Err(DocxTargetError::MalformedTargetGraph(
            "reference needs exactly one id attribute".into(),
        ));
    }
    let attribute = node.attributes().next().unwrap();
    if attribute.namespace().is_some() || attribute.name() != "id" {
        return Err(DocxTargetError::MalformedTargetGraph(
            "reference has a foreign attribute".into(),
        ));
    }
    let value = attribute.value();
    if value.is_empty()
        || value.starts_with('0')
        || !value.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(DocxTargetError::MalformedTargetGraph(
            "reference id is not canonical decimal".into(),
        ));
    }
    value
        .parse::<usize>()
        .map_err(|_| DocxTargetError::MalformedTargetGraph("reference id overflow".into()))
}

fn reference<'a, T>(items: &'a [T], ordinal: usize, kind: &str) -> Result<&'a T, DocxTargetError> {
    if ordinal == 0 {
        return Err(DocxTargetError::UnknownReference(format!("{kind}:0")));
    }
    items
        .get(ordinal - 1)
        .ok_or_else(|| DocxTargetError::UnknownReference(format!("{kind}:{ordinal}")))
}

fn decode_children(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    parent: Node<'_, '_>,
    parent_container: Option<&DocxTargetContainerV1>,
) -> Result<Vec<DocxTargetNodeV1>, DocxTargetError> {
    let mut out = Vec::new();
    for child in parent.children() {
        if child.is_text() {
            if !child.text().unwrap_or("").is_empty() {
                return Err(DocxTargetError::MalformedTargetGraph(
                    "text outside <t>".into(),
                ));
            }
            continue;
        }
        if !child.is_element() || child.tag_name().namespace().is_some() {
            return Err(DocxTargetError::MalformedTargetGraph(
                "foreign target node".into(),
            ));
        }
        match child.tag_name().name() {
            "c" => {
                let item = reference(&skeleton.containers, exact_id(child)?, "c")?;
                let children = decode_children(skeleton, child, Some(item))?;
                out.push(DocxTargetNodeV1::Container {
                    container_id: item.container_id.clone(),
                    kind: item.kind,
                    children,
                });
            }
            "t" => {
                if child.attributes().len() != 0 || child.children().any(|node| node.is_element()) {
                    return Err(DocxTargetError::MalformedTargetGraph(
                        "<t> has attributes or children".into(),
                    ));
                }
                let run = parent_container
                    .filter(|item| item.kind == DocxTargetContainerKindV1::Run)
                    .ok_or_else(|| {
                        DocxTargetError::InvalidContainerParent(
                            "<t> is not directly inside a Run".into(),
                        )
                    })?;
                let value = child.text().unwrap_or("").to_owned();
                if !is_valid_xml_text(&value) {
                    return Err(DocxTargetError::InvalidXmlCharacter);
                }
                out.push(DocxTargetNodeV1::Text {
                    destination_run_id: run.container_id.clone(),
                    destination_text_interval_id: String::new(),
                    text: value,
                });
            }
            "x" => {
                if child.has_children() {
                    return Err(DocxTargetError::MalformedTargetGraph(
                        "<x> is not empty".into(),
                    ));
                }
                let item = reference(&skeleton.opaque_codes, exact_id(child)?, "x")?;
                out.push(DocxTargetNodeV1::OpaqueCode {
                    code_id: item.code_id.clone(),
                    kind: item.kind,
                });
            }
            "a" => {
                if child.has_children() {
                    return Err(DocxTargetError::MalformedTargetGraph(
                        "<a> is not empty".into(),
                    ));
                }
                let item = reference(&skeleton.fixed_anchors, exact_id(child)?, "a")?;
                out.push(DocxTargetNodeV1::FixedAnchor {
                    anchor_id: item.anchor_id.clone(),
                    role: item.role.clone(),
                });
            }
            "f" => {
                if child.has_children() {
                    return Err(DocxTargetError::MalformedTargetGraph(
                        "<f> is not empty".into(),
                    ));
                }
                let item = reference(&skeleton.fixed_occurrences, exact_id(child)?, "f")?;
                out.push(DocxTargetNodeV1::FixedOccurrence {
                    occurrence_id: item.occurrence_id.clone(),
                });
            }
            name => {
                return Err(DocxTargetError::MalformedTargetGraph(format!(
                    "unknown target element {name}"
                )))
            }
        }
    }
    Ok(out)
}

fn annotate_target_intervals(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    nodes: &mut [DocxTargetNodeV1],
) -> Result<(), DocxTargetError> {
    for node in nodes {
        if let DocxTargetNodeV1::Container {
            container_id,
            kind,
            children,
        } = node
        {
            if *kind == DocxTargetContainerKindV1::Run {
                let run = skeleton
                    .containers
                    .iter()
                    .find(|item| item.container_id == *container_id)
                    .ok_or_else(|| DocxTargetError::UnknownReference(container_id.clone()))?;
                let boundaries: Vec<_> = children.iter().map(node_boundary).collect();
                for index in 0..children.len() {
                    if let DocxTargetNodeV1::Text {
                        destination_run_id,
                        destination_text_interval_id,
                        ..
                    } = &mut children[index]
                    {
                        let left = boundaries[..index].iter().rev().find_map(Clone::clone);
                        let right = boundaries[index + 1..].iter().find_map(Clone::clone);
                        *destination_run_id = container_id.clone();
                        *destination_text_interval_id = text_interval_id(
                            &skeleton.package_sha256,
                            &skeleton.part_uri,
                            &run.node_path,
                            left.as_ref(),
                            right.as_ref(),
                        )?;
                    }
                }
            } else {
                annotate_target_intervals(skeleton, children)?;
            }
        }
    }
    Ok(())
}

fn collect_plain_text(nodes: &[DocxTargetNodeV1]) -> String {
    let mut out = String::new();
    for node in nodes {
        match node {
            DocxTargetNodeV1::Text { text, .. } => out.push_str(text),
            DocxTargetNodeV1::Container { children, .. } => {
                out.push_str(&collect_plain_text(children))
            }
            _ => {}
        }
    }
    out
}

#[derive(Default)]
struct GraphInventory {
    containers: HashMap<String, usize>,
    opaque: HashMap<String, usize>,
    anchors: HashMap<String, usize>,
    fixed: HashMap<String, usize>,
    anchor_order: Vec<String>,
    fixed_order: Vec<String>,
}

fn bump(map: &mut HashMap<String, usize>, id: &str) -> Result<(), DocxTargetError> {
    let entry = map.entry(id.to_owned()).or_default();
    *entry += 1;
    if *entry > 1 {
        return Err(DocxTargetError::DuplicateReference(id.into()));
    }
    Ok(())
}

fn verify_graph(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    nodes: &[DocxTargetNodeV1],
) -> Result<(), DocxTargetError> {
    let mut inventory = GraphInventory::default();
    verify_nodes(skeleton, nodes, None, &mut inventory)?;
    for item in &skeleton.containers {
        if inventory.containers.get(&item.container_id) != Some(&1) {
            return Err(DocxTargetError::MissingReference(item.container_id.clone()));
        }
    }
    for item in &skeleton.opaque_codes {
        if inventory.opaque.get(&item.code_id) != Some(&1) {
            return Err(DocxTargetError::MissingReference(item.code_id.clone()));
        }
    }
    for item in &skeleton.fixed_anchors {
        if inventory.anchors.get(&item.anchor_id) != Some(&1) {
            return Err(DocxTargetError::MissingReference(item.anchor_id.clone()));
        }
    }
    for item in &skeleton.fixed_occurrences {
        if inventory.fixed.get(&item.occurrence_id) != Some(&1) {
            return Err(DocxTargetError::MissingReference(
                item.occurrence_id.clone(),
            ));
        }
    }
    let source_anchor_order: Vec<_> = skeleton
        .fixed_anchors
        .iter()
        .map(|item| item.anchor_id.clone())
        .collect();
    if inventory.anchor_order != source_anchor_order {
        return Err(DocxTargetError::UnsupportedMovement(
            "fixed anchor order changed".into(),
        ));
    }
    let source_fixed_order: Vec<_> = skeleton
        .fixed_occurrences
        .iter()
        .map(|item| item.occurrence_id.clone())
        .collect();
    if inventory.fixed_order != source_fixed_order {
        return Err(DocxTargetError::UnsupportedFixedOccurrenceTopology(
            "fixed occurrence order changed".into(),
        ));
    }
    validate_anchor_pairs(skeleton)?;
    let mut namespace_scope = skeleton.paragraph_namespaces.clone();
    validate_namespace_nodes(skeleton, nodes, None, &mut namespace_scope)?;
    Ok(())
}

fn validate_namespace_nodes(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    nodes: &[DocxTargetNodeV1],
    parent_id: Option<&str>,
    namespace_scope: &mut BTreeMap<Option<String>, String>,
) -> Result<(), DocxTargetError> {
    for node in nodes {
        match node {
            DocxTargetNodeV1::Container {
                container_id,
                children,
                ..
            } => {
                let catalog = skeleton
                    .containers
                    .iter()
                    .find(|item| item.container_id == *container_id)
                    .ok_or_else(|| DocxTargetError::UnknownReference(container_id.clone()))?;
                let template = skeleton
                    .container_templates
                    .get(container_id)
                    .ok_or_else(|| {
                        DocxTargetError::SourceCoverageMismatch(format!(
                            "missing wrapper {container_id}"
                        ))
                    })?;
                let (_, mut child_scope) =
                    close_namespaces(template, &catalog.namespace_dependencies, namespace_scope)?;
                validate_namespace_nodes(skeleton, children, Some(container_id), &mut child_scope)?;
            }
            DocxTargetNodeV1::OpaqueCode { code_id, .. } => {
                let item = skeleton
                    .opaque_codes
                    .iter()
                    .find(|item| item.code_id == *code_id)
                    .ok_or_else(|| DocxTargetError::UnknownReference(code_id.clone()))?;
                if parent_id != item.source_parent_id.as_deref() {
                    let run_id = item.carrier_run_id.as_deref().ok_or_else(|| {
                        DocxTargetError::UnsupportedPointCodeCarrier(code_id.clone())
                    })?;
                    let run = skeleton
                        .containers
                        .iter()
                        .find(|container| container.container_id == run_id)
                        .ok_or_else(|| {
                            DocxTargetError::UnsupportedPointCodeCarrier(code_id.clone())
                        })?;
                    let template = skeleton.container_templates.get(run_id).ok_or_else(|| {
                        DocxTargetError::UnsupportedPointCodeCarrier(code_id.clone())
                    })?;
                    close_namespaces(template, &run.namespace_dependencies, namespace_scope)?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn verify_nodes(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    nodes: &[DocxTargetNodeV1],
    parent: Option<&DocxTargetContainerV1>,
    inventory: &mut GraphInventory,
) -> Result<(), DocxTargetError> {
    let mut previous_was_text = false;
    let boundaries: Vec<_> = nodes.iter().map(node_boundary).collect();
    let parent_path = parent
        .map(|item| item.node_path.as_str())
        .unwrap_or(&skeleton.paragraph_path);
    for (index, node) in nodes.iter().enumerate() {
        let left = boundaries[..index].iter().rev().find_map(Clone::clone);
        let right = boundaries[index + 1..].iter().find_map(Clone::clone);
        let actual_zone = movement_zone_id(
            &skeleton.package_sha256,
            &skeleton.part_uri,
            &skeleton.paragraph_path,
            parent_path,
            left.as_ref(),
            right.as_ref(),
        )?;
        match node {
            DocxTargetNodeV1::Container {
                container_id,
                kind,
                children,
            } => {
                previous_was_text = false;
                let item = skeleton
                    .containers
                    .iter()
                    .find(|item| item.container_id == *container_id)
                    .ok_or_else(|| DocxTargetError::UnknownReference(container_id.clone()))?;
                if item.kind != *kind {
                    return Err(DocxTargetError::ReferenceKindMismatch(container_id.clone()));
                }
                bump(&mut inventory.containers, container_id)?;
                if item.movement == DocxTargetContainerMovementV1::Reorderable
                    && item.movement_zone_id != actual_zone
                {
                    return Err(DocxTargetError::UnsupportedMovement(container_id.clone()));
                }
                match item.movement {
                    DocxTargetContainerMovementV1::FixedSemanticBoundary => {
                        let actual = parent.map(|value| value.container_id.as_str());
                        let expected = match &item.source_parent {
                            DocxTargetContainerParentV1::Paragraph => None,
                            DocxTargetContainerParentV1::Container(id) => Some(id.as_str()),
                        };
                        if actual != expected {
                            return Err(DocxTargetError::InvalidContainerParent(
                                container_id.clone(),
                            ));
                        }
                    }
                    DocxTargetContainerMovementV1::Reorderable => {
                        if *kind == DocxTargetContainerKindV1::Hyperlink {
                            if parent.is_some() {
                                return Err(DocxTargetError::InvalidContainerParent(
                                    "hyperlinks cannot nest".into(),
                                ));
                            }
                        } else if *kind == DocxTargetContainerKindV1::Run {
                            if parent
                                .is_some_and(|value| value.kind == DocxTargetContainerKindV1::Run)
                            {
                                return Err(DocxTargetError::InvalidContainerParent(
                                    "Runs cannot nest".into(),
                                ));
                            }
                        }
                    }
                }
                verify_nodes(skeleton, children, Some(item), inventory)?;
                if *kind == DocxTargetContainerKindV1::Hyperlink
                    && !contains_rendered_run(skeleton, children)
                {
                    return Err(DocxTargetError::InvalidContainerParent(
                        "edited hyperlink has no rendered Run".into(),
                    ));
                }
            }
            DocxTargetNodeV1::Text {
                destination_run_id,
                destination_text_interval_id,
                text,
            } => {
                if previous_was_text {
                    return Err(DocxTargetError::NonCanonicalTargetGraph);
                }
                previous_was_text = true;
                let run = parent
                    .filter(|item| item.kind == DocxTargetContainerKindV1::Run)
                    .ok_or_else(|| {
                        DocxTargetError::InvalidContainerParent(
                            "target text is outside a Run".into(),
                        )
                    })?;
                if destination_run_id != &run.container_id {
                    return Err(DocxTargetError::InvalidContainerParent(
                        destination_run_id.clone(),
                    ));
                }
                if destination_text_interval_id.is_empty() {
                    return Err(DocxTargetError::AmbiguousTextPlacement);
                }
                if !skeleton
                    .text_templates
                    .iter()
                    .any(|item| item.source_run_id == run.container_id)
                {
                    return Err(DocxTargetError::AmbiguousTextPlacement);
                }
                if !is_valid_xml_text(text) {
                    return Err(DocxTargetError::InvalidXmlCharacter);
                }
            }
            DocxTargetNodeV1::OpaqueCode { code_id, kind } => {
                previous_was_text = false;
                let item = skeleton
                    .opaque_codes
                    .iter()
                    .find(|item| item.code_id == *code_id)
                    .ok_or_else(|| DocxTargetError::UnknownReference(code_id.clone()))?;
                if item.kind != *kind {
                    return Err(DocxTargetError::ReferenceKindMismatch(code_id.clone()));
                }
                bump(&mut inventory.opaque, code_id)?;
                let actual_parent = parent.map(|item| item.container_id.as_str());
                match item.placement {
                    DocxTargetOpaquePlacementV1::RunContent => {
                        if actual_parent != item.source_parent_id.as_deref() {
                            return Err(DocxTargetError::InvalidContainerParent(code_id.clone()));
                        }
                    }
                    DocxTargetOpaquePlacementV1::MovablePointCode => {
                        if actual_parent != item.source_parent_id.as_deref()
                            && item.carrier_run_id.is_none()
                        {
                            return Err(DocxTargetError::UnsupportedPointCodeCarrier(
                                code_id.clone(),
                            ));
                        }
                        if actual_parent != item.source_parent_id.as_deref()
                            && item.movement_zone_id.as_deref() != Some(actual_zone.as_str())
                        {
                            return Err(DocxTargetError::UnsupportedMovement(code_id.clone()));
                        }
                    }
                    DocxTargetOpaquePlacementV1::ParagraphContent => {
                        if parent.is_some() {
                            return Err(DocxTargetError::InvalidContainerParent(code_id.clone()));
                        }
                    }
                    DocxTargetOpaquePlacementV1::FixedSourcePosition => {
                        if actual_parent != item.source_parent_id.as_deref() {
                            return Err(DocxTargetError::UnsupportedMovement(code_id.clone()));
                        }
                    }
                }
            }
            DocxTargetNodeV1::FixedAnchor { anchor_id, role } => {
                previous_was_text = false;
                let item = skeleton
                    .fixed_anchors
                    .iter()
                    .find(|item| item.anchor_id == *anchor_id)
                    .ok_or_else(|| DocxTargetError::UnknownReference(anchor_id.clone()))?;
                if item.role != *role {
                    return Err(DocxTargetError::ReferenceKindMismatch(anchor_id.clone()));
                }
                if parent.map(|item| item.container_id.as_str()) != item.source_parent_id.as_deref()
                {
                    return Err(DocxTargetError::UnsupportedMovement(anchor_id.clone()));
                }
                bump(&mut inventory.anchors, anchor_id)?;
                inventory.anchor_order.push(anchor_id.clone());
            }
            DocxTargetNodeV1::FixedOccurrence { occurrence_id } => {
                previous_was_text = false;
                let item = skeleton
                    .fixed_occurrences
                    .iter()
                    .find(|item| item.occurrence_id == *occurrence_id)
                    .ok_or_else(|| DocxTargetError::UnknownReference(occurrence_id.clone()))?;
                if parent.map(|item| item.container_id.as_str()) != item.source_parent_id.as_deref()
                {
                    return Err(DocxTargetError::UnsupportedFixedOccurrenceTopology(
                        occurrence_id.clone(),
                    ));
                }
                bump(&mut inventory.fixed, occurrence_id)?;
                inventory.fixed_order.push(occurrence_id.clone());
            }
        }
    }
    Ok(())
}

fn contains_rendered_run(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    nodes: &[DocxTargetNodeV1],
) -> bool {
    nodes.iter().any(|node| match node {
        DocxTargetNodeV1::Container {
            kind: DocxTargetContainerKindV1::Run,
            ..
        } => true,
        DocxTargetNodeV1::OpaqueCode { code_id, .. } => skeleton.opaque_codes.iter().any(|item| {
            item.code_id == *code_id
                && item.placement == DocxTargetOpaquePlacementV1::MovablePointCode
        }),
        _ => false,
    })
}

fn validate_anchor_pairs(skeleton: &VerifiedDocxTargetSkeletonV1) -> Result<(), DocxTargetError> {
    let mut stack: Vec<&str> = Vec::new();
    let mut singleton = HashSet::new();
    for anchor in &skeleton.fixed_anchors {
        match &anchor.role {
            DocxTargetAnchorRoleV1::Singleton => {
                if !singleton.insert(anchor.anchor_id.as_str()) {
                    return Err(DocxTargetError::UnsupportedMovement(
                        "duplicate singleton anchor".into(),
                    ));
                }
            }
            DocxTargetAnchorRoleV1::Start(pair) => stack.push(pair),
            DocxTargetAnchorRoleV1::End(pair) => {
                if stack.pop() != Some(pair.as_str()) {
                    return Err(DocxTargetError::UnsupportedMovement(
                        "crossed or unmatched anchor pair".into(),
                    ));
                }
            }
        }
    }
    if !stack.is_empty() {
        return Err(DocxTargetError::UnsupportedMovement(
            "unclosed anchor pair".into(),
        ));
    }
    Ok(())
}

fn anchor_catalog_error(anchors: &[DocxTargetAnchorV1]) -> Option<String> {
    let mut stack: Vec<&str> = Vec::new();
    let mut seen = HashSet::new();
    for anchor in anchors {
        if !seen.insert(anchor.anchor_id.as_str()) {
            return Some("duplicate-anchor-id".into());
        }
        match &anchor.role {
            DocxTargetAnchorRoleV1::Singleton => {}
            DocxTargetAnchorRoleV1::Start(pair) => stack.push(pair),
            DocxTargetAnchorRoleV1::End(pair) if stack.pop() == Some(pair.as_str()) => {}
            DocxTargetAnchorRoleV1::End(_) => return Some("crossed-or-unmatched-anchor".into()),
        }
    }
    if stack.is_empty() {
        None
    } else {
        Some("unclosed-anchor".into())
    }
}

fn clear_graph(
    skeleton: &VerifiedDocxTargetSkeletonV1,
) -> Result<VerifiedDocxTargetGraphV1, DocxTargetError> {
    let mut nodes = skeleton.source_nodes.clone();
    remove_text(&mut nodes);
    verify_graph(skeleton, &nodes)?;
    let canonical = encode_nodes_from_catalogs(
        &nodes,
        &skeleton.containers,
        &skeleton.opaque_codes,
        &skeleton.fixed_anchors,
        &skeleton.fixed_occurrences,
    )?;
    Ok(VerifiedDocxTargetGraphV1 {
        canonical,
        nodes,
        plain_text: String::new(),
    })
}

fn remove_text(nodes: &mut Vec<DocxTargetNodeV1>) {
    nodes.retain(|node| !matches!(node, DocxTargetNodeV1::Text { .. }));
    for node in nodes {
        if let DocxTargetNodeV1::Container { children, .. } = node {
            remove_text(children);
        }
    }
}

fn target_graph_digest(
    context: &DocxTargetAuthoringContextV1,
    target_present: bool,
    canonical: &str,
) -> Result<String, DocxTargetError> {
    let source =
        hex::decode(&context.source_graph_sha256).map_err(|_| DocxTargetError::StaleSourceGraph)?;
    let skeleton = hex::decode(&context.target_skeleton_sha256)
        .map_err(|_| DocxTargetError::StaleTargetSkeleton)?;
    if source.len() != 32 {
        return Err(DocxTargetError::StaleSourceGraph);
    }
    if skeleton.len() != 32 {
        return Err(DocxTargetError::StaleTargetSkeleton);
    }
    let mut transcript = Vec::new();
    append_lp(&mut transcript, b"HOUSECAT-DOCX-TARGET-GRAPH");
    transcript.extend_from_slice(&1u64.to_be_bytes());
    append_lp(&mut transcript, context.document_epoch.as_bytes());
    append_lp(&mut transcript, context.segment_id.as_bytes());
    append_lp(&mut transcript, &source);
    append_lp(&mut transcript, &skeleton);
    transcript.push(u8::from(target_present));
    append_lp(&mut transcript, canonical.as_bytes());
    Ok(sha256(&transcript))
}

fn validate_authoring_context(
    context: &DocxTargetAuthoringContextV1,
    skeleton: &VerifiedDocxTargetSkeletonV1,
) -> Result<(), DocxTargetError> {
    if context.document_epoch.is_nil() {
        return Err(DocxTargetError::StaleDocumentEpoch);
    }
    if context.source_graph_sha256 != skeleton.source_graph_sha256 {
        return Err(DocxTargetError::StaleSourceGraph);
    }
    if context.target_skeleton_sha256 != skeleton.target_skeleton_sha256 {
        return Err(DocxTargetError::StaleTargetSkeleton);
    }
    Ok(())
}

pub fn author_docx_target_v1(
    context: &DocxTargetAuthoringContextV1,
    skeleton: &VerifiedDocxTargetSkeletonV1,
    intent: DocxTargetIntentV1,
) -> Result<DocxCanonicalTargetStateV1, DocxTargetError> {
    validate_authoring_context(context, skeleton)?;
    let (target, target_present, plain_text) = match intent {
        DocxTargetIntentV1::Unset => (String::new(), false, String::new()),
        DocxTargetIntentV1::Clear => {
            require_editable(skeleton)?;
            (String::new(), true, String::new())
        }
        DocxTargetIntentV1::Graph(draft) => {
            require_editable(skeleton)?;
            let supplied = collect_draft_intervals(&draft.roots);
            let mut nodes = resolve_draft(skeleton, &draft.roots)?;
            annotate_target_intervals(skeleton, &mut nodes)?;
            let resolved = collect_node_intervals(&nodes);
            if supplied != resolved {
                return Err(DocxTargetError::AmbiguousTextPlacement);
            }
            verify_graph(skeleton, &nodes)?;
            let canonical = encode_nodes_from_catalogs(
                &nodes,
                &skeleton.containers,
                &skeleton.opaque_codes,
                &skeleton.fixed_anchors,
                &skeleton.fixed_occurrences,
            )?;
            let plain = collect_plain_text(&nodes);
            (canonical, true, plain)
        }
    };
    let target_graph_sha256 = target_graph_digest(context, target_present, &target)?;
    Ok(DocxCanonicalTargetStateV1 {
        target,
        target_present,
        plain_text,
        target_graph_sha256,
    })
}

pub fn project_docx_target_v1(
    context: &DocxTargetAuthoringContextV1,
    skeleton: &VerifiedDocxTargetSkeletonV1,
    state: &DocxTargetStateV1,
    limits: &DocxTargetCodecLimitsV1,
) -> Result<DocxTargetContentProjectionV1, DocxTargetError> {
    validate_authoring_context(context, skeleton)?;
    let (present, canonical, nodes, plain_text) = match state {
        DocxTargetStateV1::Absent => (false, "", Vec::new(), String::new()),
        DocxTargetStateV1::PresentEmpty => {
            require_editable(skeleton)?;
            let graph = clear_graph(skeleton)?;
            (true, "", graph.nodes, graph.plain_text)
        }
        DocxTargetStateV1::PresentGraph(fragment) => {
            let graph = decode_docx_target_fragment_v1(skeleton, fragment.as_bytes(), limits)?;
            (true, fragment.as_str(), graph.nodes, graph.plain_text)
        }
    };
    Ok(DocxTargetContentProjectionV1 {
        present,
        plain_text,
        nodes,
        target_graph_sha256: target_graph_digest(context, present, canonical)?,
    })
}

fn collect_draft_intervals(nodes: &[DocxTargetDraftNodeV1]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for node in nodes {
        match node {
            DocxTargetDraftNodeV1::Container { children, .. } => {
                out.extend(collect_draft_intervals(children))
            }
            DocxTargetDraftNodeV1::Text {
                destination_run_id,
                destination_text_interval_id,
                ..
            } => {
                out.push((
                    destination_run_id.clone(),
                    destination_text_interval_id.clone(),
                ));
            }
            _ => {}
        }
    }
    out
}

fn collect_node_intervals(nodes: &[DocxTargetNodeV1]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for node in nodes {
        match node {
            DocxTargetNodeV1::Container { children, .. } => {
                out.extend(collect_node_intervals(children))
            }
            DocxTargetNodeV1::Text {
                destination_run_id,
                destination_text_interval_id,
                ..
            } => {
                out.push((
                    destination_run_id.clone(),
                    destination_text_interval_id.clone(),
                ));
            }
            _ => {}
        }
    }
    out
}

fn resolve_draft(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    nodes: &[DocxTargetDraftNodeV1],
) -> Result<Vec<DocxTargetNodeV1>, DocxTargetError> {
    nodes
        .iter()
        .map(|node| match node {
            DocxTargetDraftNodeV1::Container {
                container_id,
                children,
            } => {
                let item = skeleton
                    .containers
                    .iter()
                    .find(|item| item.container_id == *container_id)
                    .ok_or_else(|| DocxTargetError::UnknownReference(container_id.clone()))?;
                Ok(DocxTargetNodeV1::Container {
                    container_id: container_id.clone(),
                    kind: item.kind,
                    children: resolve_draft(skeleton, children)?,
                })
            }
            DocxTargetDraftNodeV1::Text {
                destination_run_id,
                destination_text_interval_id,
                text,
            } => {
                if !is_valid_xml_text(text) {
                    return Err(DocxTargetError::InvalidXmlCharacter);
                }
                Ok(DocxTargetNodeV1::Text {
                    destination_run_id: destination_run_id.clone(),
                    destination_text_interval_id: destination_text_interval_id.clone(),
                    text: text.clone(),
                })
            }
            DocxTargetDraftNodeV1::OpaqueCode { code_id } => {
                let item = skeleton
                    .opaque_codes
                    .iter()
                    .find(|item| item.code_id == *code_id)
                    .ok_or_else(|| DocxTargetError::UnknownReference(code_id.clone()))?;
                Ok(DocxTargetNodeV1::OpaqueCode {
                    code_id: code_id.clone(),
                    kind: item.kind,
                })
            }
            DocxTargetDraftNodeV1::FixedAnchor { anchor_id } => {
                let item = skeleton
                    .fixed_anchors
                    .iter()
                    .find(|item| item.anchor_id == *anchor_id)
                    .ok_or_else(|| DocxTargetError::UnknownReference(anchor_id.clone()))?;
                Ok(DocxTargetNodeV1::FixedAnchor {
                    anchor_id: anchor_id.clone(),
                    role: item.role.clone(),
                })
            }
            DocxTargetDraftNodeV1::FixedOccurrence { occurrence_id } => {
                if !skeleton
                    .fixed_occurrences
                    .iter()
                    .any(|item| item.occurrence_id == *occurrence_id)
                {
                    return Err(DocxTargetError::UnknownReference(occurrence_id.clone()));
                }
                Ok(DocxTargetNodeV1::FixedOccurrence {
                    occurrence_id: occurrence_id.clone(),
                })
            }
        })
        .collect()
}

pub fn author_docx_plain_target_v1(
    context: &DocxTargetAuthoringContextV1,
    skeleton: &VerifiedDocxTargetSkeletonV1,
    text: &str,
    placement: DocxPlainTextPlacementV1,
) -> Result<DocxCanonicalTargetStateV1, DocxTargetError> {
    validate_authoring_context(context, skeleton)?;
    require_editable(skeleton)?;
    if !is_valid_xml_text(text) {
        return Err(DocxTargetError::InvalidXmlCharacter);
    }
    let interval = match placement {
        DocxPlainTextPlacementV1::OnlyWritableTextInterval => {
            if skeleton.text_intervals.len() != 1 {
                return Err(DocxTargetError::AmbiguousTextPlacement);
            }
            skeleton.text_intervals[0].interval_id.clone()
        }
        DocxPlainTextPlacementV1::ExactTextInterval { interval_id } => interval_id,
    };
    if !skeleton
        .text_intervals
        .iter()
        .any(|item| item.interval_id == interval)
    {
        return Err(DocxTargetError::AmbiguousTextPlacement);
    }
    let mut nodes = skeleton.source_nodes.clone();
    if !replace_interval_text(&mut nodes, &interval, text) {
        return Err(DocxTargetError::AmbiguousTextPlacement);
    }
    verify_graph(skeleton, &nodes)?;
    let draft = nodes_to_draft(&nodes);
    author_docx_target_v1(
        context,
        skeleton,
        DocxTargetIntentV1::Graph(DocxTargetGraphDraftV1 { roots: draft }),
    )
}

fn replace_interval_text(nodes: &mut Vec<DocxTargetNodeV1>, interval: &str, value: &str) -> bool {
    let mut inserted = false;
    for node in nodes.iter_mut() {
        if let DocxTargetNodeV1::Container { children, .. } = node {
            if replace_interval_text(children, interval, value) {
                inserted = true;
            }
        }
    }
    let mut first = None;
    let mut run_id = None;
    let mut non_text_before = 0usize;
    for (index, node) in nodes.iter().enumerate() {
        if let DocxTargetNodeV1::Text {
            destination_run_id,
            destination_text_interval_id,
            ..
        } = node
        {
            if destination_text_interval_id == interval && first.is_none() {
                first = Some(index);
                run_id = Some(destination_run_id.clone());
            }
        } else if first.is_none() {
            non_text_before += 1;
        }
    }
    nodes.retain(|node| !matches!(node, DocxTargetNodeV1::Text { .. }));
    if first.is_some() {
        nodes.insert(
            non_text_before.min(nodes.len()),
            DocxTargetNodeV1::Text {
                destination_run_id: run_id.unwrap(),
                destination_text_interval_id: interval.into(),
                text: value.into(),
            },
        );
        inserted = true;
    }
    inserted
}

fn nodes_to_draft(nodes: &[DocxTargetNodeV1]) -> Vec<DocxTargetDraftNodeV1> {
    nodes
        .iter()
        .map(|node| match node {
            DocxTargetNodeV1::Container {
                container_id,
                children,
                ..
            } => DocxTargetDraftNodeV1::Container {
                container_id: container_id.clone(),
                children: nodes_to_draft(children),
            },
            DocxTargetNodeV1::Text {
                destination_run_id,
                destination_text_interval_id,
                text,
            } => DocxTargetDraftNodeV1::Text {
                destination_run_id: destination_run_id.clone(),
                destination_text_interval_id: destination_text_interval_id.clone(),
                text: text.clone(),
            },
            DocxTargetNodeV1::OpaqueCode { code_id, .. } => DocxTargetDraftNodeV1::OpaqueCode {
                code_id: code_id.clone(),
            },
            DocxTargetNodeV1::FixedAnchor { anchor_id, .. } => DocxTargetDraftNodeV1::FixedAnchor {
                anchor_id: anchor_id.clone(),
            },
            DocxTargetNodeV1::FixedOccurrence { occurrence_id } => {
                DocxTargetDraftNodeV1::FixedOccurrence {
                    occurrence_id: occurrence_id.clone(),
                }
            }
        })
        .collect()
}

fn render_package(
    document: &DocxPreservedDocument,
    skeletons: &VerifiedDocxTargetSkeletonSetV1,
    coverage: &VerifiedDocxTargetCoverageV1,
) -> Result<Vec<u8>, DocxTargetError> {
    let mut changes: HashMap<&str, Vec<(Range<usize>, Vec<u8>)>> = HashMap::new();
    for unit in &coverage.units {
        let skeleton = skeletons.units.get(unit.skeleton_index).ok_or_else(|| {
            DocxTargetError::TargetCoverageMismatch("write plan skeleton index is invalid".into())
        })?;
        let Some(graph) = unit.graph.as_ref() else {
            continue;
        };
        if graph.canonical == skeleton.source_canonical {
            continue;
        }
        let mut rendered = skeleton.paragraph_open.clone();
        rendered.extend_from_slice(&skeleton.paragraph_fixed_prefix);
        let mut scope = skeleton.paragraph_namespaces.clone();
        render_nodes(skeleton, &graph.nodes, None, &mut scope, &mut rendered)?;
        rendered.extend_from_slice(&skeleton.paragraph_close);
        changes
            .entry(skeleton.part_uri.as_str())
            .or_default()
            .push((skeleton.paragraph_range.clone(), rendered));
    }
    if changes.is_empty() {
        return Ok(document.original_package.clone());
    }
    let mut parts: HashMap<String, Vec<u8>> = HashMap::new();
    for (uri, mut edits) in changes {
        let mut bytes = document
            .member_payloads
            .get(uri)
            .ok_or_else(|| {
                DocxTargetError::SourceCoverageMismatch(format!("missing immutable part {uri}"))
            })?
            .clone();
        edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
        for (range, replacement) in edits {
            bytes.splice(range, replacement);
        }
        parts.insert(uri.into(), bytes);
    }
    let mut archive = ZipArchive::new(Cursor::new(document.original_package.as_slice()))
        .map_err(|error| DocxTargetError::Io(error.to_string()))?;
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for index in 0..archive.len() {
        let file = archive
            .by_index(index)
            .map_err(|error| DocxTargetError::Io(error.to_string()))?;
        let name = file.name().to_owned();
        if let Some(content) = parts.get(&name) {
            let options = file.options();
            writer
                .start_file(&name, options)
                .map_err(|error| DocxTargetError::Io(error.to_string()))?;
            writer.write_all(content)?;
        } else {
            writer
                .raw_copy_file(file)
                .map_err(|error| DocxTargetError::Io(error.to_string()))?;
        }
    }
    writer
        .finish()
        .map(|cursor| cursor.into_inner())
        .map_err(|error| DocxTargetError::Io(error.to_string()))
}

fn render_nodes(
    skeleton: &VerifiedDocxTargetSkeletonV1,
    nodes: &[DocxTargetNodeV1],
    parent_id: Option<&str>,
    namespace_scope: &mut BTreeMap<Option<String>, String>,
    out: &mut Vec<u8>,
) -> Result<(), DocxTargetError> {
    for node in nodes {
        match node {
            DocxTargetNodeV1::Container {
                container_id,
                children,
                ..
            } => {
                let catalog = skeleton
                    .containers
                    .iter()
                    .find(|item| item.container_id == *container_id)
                    .ok_or_else(|| DocxTargetError::UnknownReference(container_id.clone()))?;
                let template = skeleton
                    .container_templates
                    .get(container_id)
                    .ok_or_else(|| {
                        DocxTargetError::SourceCoverageMismatch(format!(
                            "missing wrapper {container_id}"
                        ))
                    })?;
                let (open, child_scope) =
                    close_namespaces(template, &catalog.namespace_dependencies, namespace_scope)?;
                out.extend_from_slice(&open);
                out.extend_from_slice(&template.fixed_prefix);
                out.extend_from_slice(&template.content_open);
                let mut child_scope = child_scope;
                render_nodes(
                    skeleton,
                    children,
                    Some(container_id),
                    &mut child_scope,
                    out,
                )?;
                out.extend_from_slice(&template.content_close);
                out.extend_from_slice(&template.close);
            }
            DocxTargetNodeV1::Text {
                destination_run_id,
                text,
                ..
            } => {
                if parent_id != Some(destination_run_id.as_str()) {
                    return Err(DocxTargetError::InvalidContainerParent(
                        destination_run_id.clone(),
                    ));
                }
                let shell = skeleton
                    .text_shells
                    .get(destination_run_id)
                    .ok_or(DocxTargetError::AmbiguousTextPlacement)?;
                let raw = std::str::from_utf8(&shell.start_tag)
                    .map_err(|error| DocxTargetError::OutputValidationFailed(error.to_string()))?
                    .to_owned();
                let preserve = needs_xml_space_preserve(text);
                let mut start = if shell.span.self_closing {
                    open_self_closing_tag(&raw).map_err(parser_to_target)?
                } else {
                    raw
                };
                if preserve {
                    start = set_xml_space_preserve(&start, shell.span.has_xml_space, false)
                        .map_err(parser_to_target)?;
                }
                out.extend_from_slice(start.as_bytes());
                out.extend_from_slice(
                    replacement_xml(&shell.span, text)
                        .map_err(parser_to_target)?
                        .as_bytes(),
                );
                out.extend_from_slice(shell.span.end_tag.as_bytes());
            }
            DocxTargetNodeV1::OpaqueCode { code_id, .. } => {
                let item = skeleton
                    .opaque_codes
                    .iter()
                    .find(|item| item.code_id == *code_id)
                    .ok_or_else(|| DocxTargetError::UnknownReference(code_id.clone()))?;
                let payload = skeleton.opaque_payloads.get(code_id).ok_or_else(|| {
                    DocxTargetError::SourceCoverageMismatch(format!(
                        "missing code payload {code_id}"
                    ))
                })?;
                if parent_id == item.source_parent_id.as_deref() {
                    out.extend_from_slice(&payload.bytes);
                } else {
                    if item.placement != DocxTargetOpaquePlacementV1::MovablePointCode {
                        return Err(DocxTargetError::UnsupportedPointCodeCarrier(
                            code_id.clone(),
                        ));
                    }
                    let run_id = item.carrier_run_id.as_deref().ok_or_else(|| {
                        DocxTargetError::UnsupportedPointCodeCarrier(code_id.clone())
                    })?;
                    let run = skeleton
                        .containers
                        .iter()
                        .find(|container| container.container_id == run_id)
                        .ok_or_else(|| {
                            DocxTargetError::UnsupportedPointCodeCarrier(code_id.clone())
                        })?;
                    let template = skeleton.container_templates.get(run_id).ok_or_else(|| {
                        DocxTargetError::UnsupportedPointCodeCarrier(code_id.clone())
                    })?;
                    let (open, _) =
                        close_namespaces(template, &run.namespace_dependencies, namespace_scope)?;
                    out.extend_from_slice(&open);
                    out.extend_from_slice(&template.fixed_prefix);
                    out.extend_from_slice(&payload.bytes);
                    out.extend_from_slice(&template.close);
                }
            }
            DocxTargetNodeV1::FixedAnchor { anchor_id, .. } => {
                out.extend_from_slice(
                    &skeleton
                        .anchor_payloads
                        .get(anchor_id)
                        .ok_or_else(|| {
                            DocxTargetError::SourceCoverageMismatch(format!(
                                "missing anchor payload {anchor_id}"
                            ))
                        })?
                        .bytes,
                );
            }
            DocxTargetNodeV1::FixedOccurrence { occurrence_id } => {
                out.extend_from_slice(
                    &skeleton
                        .fixed_payloads
                        .get(occurrence_id)
                        .ok_or_else(|| {
                            DocxTargetError::SourceCoverageMismatch(format!(
                                "missing fixed payload {occurrence_id}"
                            ))
                        })?
                        .bytes,
                );
            }
        }
    }
    Ok(())
}

fn close_namespaces(
    template: &ContainerTemplate,
    dependencies: &[DocxNamespaceDependencyV1],
    destination: &BTreeMap<Option<String>, String>,
) -> Result<(Vec<u8>, BTreeMap<Option<String>, String>), DocxTargetError> {
    let mut declarations = BTreeMap::<Option<String>, String>::new();
    for dependency in dependencies {
        let prefix = match &dependency.prefix {
            DocxNamespacePrefixV1::Default => None,
            DocxNamespacePrefixV1::Named(prefix) => Some(prefix.clone()),
        };
        if let Some(local) = template.local_namespaces.get(&prefix) {
            if local != &dependency.namespace_uri {
                return Err(DocxTargetError::NamespaceClosureConflict(
                    "source local namespace conflicts with catalog".into(),
                ));
            }
        } else if destination.get(&prefix) != Some(&dependency.namespace_uri) {
            if matches!(prefix.as_deref(), Some("xml" | "xmlns")) {
                return Err(DocxTargetError::NamespaceClosureConflict(
                    "reserved prefix cannot be rebound".into(),
                ));
            }
            declarations.insert(prefix, dependency.namespace_uri.clone());
        }
    }
    let mut open = template.open.clone();
    if !declarations.is_empty() {
        let close = open.iter().rposition(|byte| *byte == b'>').ok_or_else(|| {
            DocxTargetError::NamespaceClosureConflict("wrapper has no close delimiter".into())
        })?;
        let insert = if close > 0 && open[close - 1] == b'/' {
            close - 1
        } else {
            close
        };
        let mut patch = Vec::new();
        for (prefix, uri) in &declarations {
            patch.extend_from_slice(match prefix {
                None => b" xmlns=\"".as_slice(),
                Some(_) => b" xmlns:".as_slice(),
            });
            if let Some(prefix) = prefix {
                patch.extend_from_slice(prefix.as_bytes());
                patch.extend_from_slice(b"=\"");
            }
            patch.extend_from_slice(escape_xml_attribute(uri).as_bytes());
            patch.push(b'"');
        }
        open.splice(insert..insert, patch);
    }
    let mut scope = destination.clone();
    for (prefix, uri) in &template.local_namespaces {
        scope.insert(prefix.clone(), uri.clone());
    }
    for (prefix, uri) in declarations {
        scope.insert(prefix, uri);
    }
    Ok((open, scope))
}

fn escape_xml_attribute(value: &str) -> String {
    value.chars().fold(String::new(), |mut out, ch| {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
        out
    })
}

fn parser_to_target(error: ParserError) -> DocxTargetError {
    DocxTargetError::OutputValidationFailed(error.to_string())
}

fn validate_target_output(
    source: &DocxPreservedDocument,
    skeletons: &VerifiedDocxTargetSkeletonSetV1,
    coverage: &VerifiedDocxTargetCoverageV1,
    bytes: &[u8],
) -> Result<(), DocxTargetError> {
    if coverage
        .units
        .iter()
        .all(|unit| matches!(unit.state, DocxTargetStateV1::Absent))
    {
        if bytes != source.original_package {
            return Err(DocxTargetError::OutputValidationFailed(
                "absent export changed package bytes".into(),
            ));
        }
        return Ok(());
    }
    let reparsed = DocxPreservedDocument::parse(bytes, source.limits)
        .map_err(|error| DocxTargetError::OutputValidationFailed(error.to_string()))?;
    if source.members.len() != reparsed.members.len() {
        return Err(DocxTargetError::OutputValidationFailed(
            "package member count changed".into(),
        ));
    }
    let changed_parts: HashSet<&str> = coverage
        .units
        .iter()
        .filter_map(|unit| {
            let graph = unit.graph.as_ref()?;
            let skeleton = &skeletons.units[unit.skeleton_index];
            (graph.canonical != skeleton.source_canonical).then_some(skeleton.part_uri.as_str())
        })
        .collect();
    for member in &source.members {
        let output = reparsed
            .members
            .iter()
            .find(|item| item.uri == member.uri)
            .ok_or_else(|| {
                DocxTargetError::OutputValidationFailed(format!("lost member {}", member.uri))
            })?;
        if !changed_parts.contains(member.uri.as_str())
            && output.uncompressed_sha256 != member.uncompressed_sha256
        {
            return Err(DocxTargetError::OutputValidationFailed(format!(
                "changed untouched member {}",
                member.uri
            )));
        }
    }
    for unit in &coverage.units {
        let Some(graph) = &unit.graph else {
            continue;
        };
        let skeleton = &skeletons.units[unit.skeleton_index];
        if !reparsed.paragraph_manifests_v1.iter().any(|paragraph| {
            paragraph.part_uri == skeleton.part_uri
                && paragraph.paragraph_path == skeleton.paragraph_path
        }) {
            return Err(DocxTargetError::OutputValidationFailed(format!(
                "lost paragraph {}",
                skeleton.paragraph_path
            )));
        }
        let output_text: String = reparsed
            .spans
            .iter()
            .filter(|span| {
                span.part_uri == skeleton.part_uri && span.paragraph_path == skeleton.paragraph_path
            })
            .map(|span| span.source.as_str())
            .collect();
        if output_text != graph.plain_text {
            return Err(DocxTargetError::OutputValidationFailed(format!(
                "paragraph text mismatch {}",
                skeleton.paragraph_path
            )));
        }
        let output_manifest = reparsed
            .paragraph_manifests_v1
            .iter()
            .find(|paragraph| {
                paragraph.part_uri == skeleton.part_uri
                    && paragraph.paragraph_path == skeleton.paragraph_path
            })
            .unwrap();
        let mut expected_opaque: Vec<_> = skeleton
            .opaque_codes
            .iter()
            .map(|item| (item.kind.as_str(), item.payload_sha256.as_str()))
            .collect();
        let mut actual_opaque: Vec<_> = output_manifest
            .items
            .iter()
            .filter_map(|item| match item {
                DocxParagraphItemV1::OpaqueCode {
                    kind,
                    payload_sha256,
                    ..
                } => Some((kind.as_str(), payload_sha256.as_str())),
                _ => None,
            })
            .collect();
        expected_opaque.sort_unstable();
        actual_opaque.sort_unstable();
        if actual_opaque != expected_opaque {
            return Err(DocxTargetError::OutputValidationFailed(format!(
                "opaque payload mismatch {}",
                skeleton.paragraph_path
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const SOURCE_FIXTURE: &[u8] =
        include_bytes!("../../../../tests/fixtures/docx-source-graph/source-graph.docx");

    fn parsed() -> DocxPreservedDocument {
        DocxPreservedDocument::parse(SOURCE_FIXTURE, super::super::DocxArchiveLimits::default())
            .unwrap()
    }

    fn context(skeleton: &VerifiedDocxTargetSkeletonV1) -> DocxTargetAuthoringContextV1 {
        DocxTargetAuthoringContextV1 {
            segment_id: Uuid::parse_str("aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee").unwrap(),
            expected_segment_revision: 7,
            document_epoch: Uuid::parse_str("12345678-1234-4234-8234-123456789abc").unwrap(),
            source_graph_sha256: skeleton.source_graph_sha256.clone(),
            target_skeleton_sha256: skeleton.target_skeleton_sha256.clone(),
        }
    }

    fn snapshots(
        skeletons: &VerifiedDocxTargetSkeletonSetV1,
        first: DocxTargetStateV1,
    ) -> Vec<DocxTargetUnitSnapshotV1> {
        skeletons
            .units
            .iter()
            .enumerate()
            .map(|(index, unit)| DocxTargetUnitSnapshotV1 {
                part_uri: unit.part_uri.clone(),
                paragraph_path: unit.paragraph_path.clone(),
                source_graph_sha256: unit.source_graph_sha256.clone(),
                target_skeleton_sha256: unit.target_skeleton_sha256.clone(),
                state: if index == 0 {
                    first.clone()
                } else {
                    DocxTargetStateV1::Absent
                },
            })
            .collect()
    }

    #[test]
    fn target_skeleton_is_complete_deterministic_and_source_bound() {
        let document = parsed();
        let first = document.target_skeletons_v1().unwrap();
        let second = document.target_skeletons_v1().unwrap();
        assert_eq!(first.units.len(), document.paragraph_manifests_v1.len());
        assert_eq!(
            first
                .units
                .iter()
                .map(|unit| unit.target_skeleton_sha256.as_str())
                .collect::<Vec<_>>(),
            second
                .units
                .iter()
                .map(|unit| unit.target_skeleton_sha256.as_str())
                .collect::<Vec<_>>()
        );
        for unit in &first.units {
            let source_text_nodes = unit.text_templates.len();
            fn count(nodes: &[DocxSourceTargetNodeV1]) -> usize {
                nodes
                    .iter()
                    .map(|node| match node {
                        DocxSourceTargetNodeV1::TextTemplate { .. } => 1,
                        DocxSourceTargetNodeV1::Container { children, .. } => count(children),
                        _ => 0,
                    })
                    .sum()
            }
            assert_eq!(count(&unit.source_tree), source_text_nodes);
        }
    }

    #[test]
    fn canonical_codec_round_trips_source_and_rejects_alternate_spelling() {
        let document = parsed();
        let skeletons = document.target_skeletons_v1().unwrap();
        let unit = &skeletons.units[0];
        let decoded = decode_docx_target_fragment_v1(
            unit,
            unit.source_canonical.as_bytes(),
            &DocxTargetCodecLimitsV1::default(),
        )
        .unwrap();
        assert_eq!(decoded.canonical(), unit.source_canonical);
        assert_eq!(decoded.plain_text(), collect_plain_text(&unit.source_nodes));
        let alternate = unit.source_canonical.replacen("id=\"1\"", "id='1'", 1);
        assert_eq!(
            decode_docx_target_fragment_v1(
                unit,
                alternate.as_bytes(),
                &DocxTargetCodecLimitsV1::default()
            )
            .unwrap_err(),
            DocxTargetError::NonCanonicalTargetGraph
        );
    }

    #[test]
    fn codec_rejects_missing_duplicate_malformed_and_oversized_graphs() {
        let document = parsed();
        let skeletons = document.target_skeletons_v1().unwrap();
        let unit = &skeletons.units[0];
        let duplicate = format!("{}{}", unit.source_canonical, unit.source_canonical);
        assert!(matches!(
            decode_docx_target_fragment_v1(
                unit,
                duplicate.as_bytes(),
                &DocxTargetCodecLimitsV1::default()
            ),
            Err(DocxTargetError::DuplicateReference(_))
        ));
        assert!(matches!(
            decode_docx_target_fragment_v1(
                unit,
                b"<!DOCTYPE x><c id=\"1\"></c>",
                &DocxTargetCodecLimitsV1::default()
            ),
            Err(DocxTargetError::MalformedTargetGraph(_))
        ));
        let mut limits = DocxTargetCodecLimitsV1::default();
        limits.max_fragment_bytes = 1;
        assert_eq!(
            decode_docx_target_fragment_v1(unit, unit.source_canonical.as_bytes(), &limits)
                .unwrap_err(),
            DocxTargetError::TargetLimitExceeded("fragment bytes")
        );
    }

    #[test]
    fn draft_requires_exact_destination_run_and_text_interval() {
        let document = parsed();
        let skeletons = document.target_skeletons_v1().unwrap();
        let unit = &skeletons.units[0];
        let mut draft = nodes_to_draft(&unit.source_nodes);
        fn corrupt(nodes: &mut [DocxTargetDraftNodeV1]) -> bool {
            for node in nodes {
                match node {
                    DocxTargetDraftNodeV1::Text {
                        destination_text_interval_id,
                        ..
                    } => {
                        *destination_text_interval_id = "wrong-interval".into();
                        return true;
                    }
                    DocxTargetDraftNodeV1::Container { children, .. } => {
                        if corrupt(children) {
                            return true;
                        }
                    }
                    _ => {}
                }
            }
            false
        }
        assert!(corrupt(&mut draft));
        assert_eq!(
            author_docx_target_v1(
                &context(unit),
                unit,
                DocxTargetIntentV1::Graph(DocxTargetGraphDraftV1 { roots: draft })
            )
            .unwrap_err(),
            DocxTargetError::AmbiguousTextPlacement
        );
    }

    #[test]
    fn absent_and_present_empty_are_distinct_and_absent_is_exact_package_noop() {
        let document = parsed();
        let skeletons = document.target_skeletons_v1().unwrap();
        let unit = &skeletons.units[0];
        let unset = author_docx_target_v1(&context(unit), unit, DocxTargetIntentV1::Unset).unwrap();
        let clear = author_docx_target_v1(&context(unit), unit, DocxTargetIntentV1::Clear).unwrap();
        assert!(!unset.target_present);
        assert!(clear.target_present);
        assert_ne!(unset.target_graph_sha256, clear.target_graph_sha256);

        let coverage = document
            .verify_target_coverage_v1(
                &skeletons,
                &snapshots(&skeletons, DocxTargetStateV1::Absent),
                DocxTargetCodecLimitsV1::default(),
            )
            .unwrap();
        let directory = tempfile::tempdir().unwrap();
        let output = directory.path().join("noop.docx");
        document
            .write_target_document_v1(&output, &skeletons, &coverage)
            .unwrap();
        assert_eq!(fs::read(output).unwrap(), SOURCE_FIXTURE);
    }

    #[test]
    fn explicit_plain_interval_preserves_literal_text_and_writes_all_unit_coverage() {
        let document = parsed();
        let skeletons = document.target_skeletons_v1().unwrap();
        let unit = &skeletons.units[0];
        let interval = unit.text_intervals[0].interval_id.clone();
        let authored = author_docx_plain_target_v1(
            &context(unit),
            unit,
            " 右<&>\r左 ",
            DocxPlainTextPlacementV1::ExactTextInterval {
                interval_id: interval,
            },
        )
        .unwrap();
        assert!(authored.target.contains("&lt;&amp;&gt;&#xD;"));
        let coverage = document
            .verify_target_coverage_v1(
                &skeletons,
                &snapshots(
                    &skeletons,
                    DocxTargetStateV1::PresentGraph(authored.target.clone()),
                ),
                DocxTargetCodecLimitsV1::default(),
            )
            .unwrap();
        let directory = tempfile::tempdir().unwrap();
        let output = directory.path().join("edited.docx");
        document
            .write_target_document_v1(&output, &skeletons, &coverage)
            .unwrap();
        let reparsed = DocxPreservedDocument::parse(
            &fs::read(output).unwrap(),
            super::super::DocxArchiveLimits::default(),
        )
        .unwrap();
        assert!(reparsed
            .spans
            .iter()
            .any(|span| span.source == " 右<&>\r左 "));
    }

    #[test]
    fn styled_runs_and_hyperlink_can_reorder_within_their_verified_zone() {
        let document = parsed();
        let skeletons = document.target_skeletons_v1().unwrap();
        let unit = &skeletons.units[0];
        let mut roots = nodes_to_draft(&unit.source_nodes);
        roots.swap(0, 1);
        let authored = author_docx_target_v1(
            &context(unit),
            unit,
            DocxTargetIntentV1::Graph(DocxTargetGraphDraftV1 { roots }),
        )
        .unwrap();
        assert_ne!(authored.target, unit.source_canonical);
        let decoded = decode_docx_target_fragment_v1(
            unit,
            authored.target.as_bytes(),
            &DocxTargetCodecLimitsV1::default(),
        )
        .unwrap();
        assert_eq!(decoded.canonical(), authored.target);
    }

    #[test]
    fn clone_safe_point_code_detaches_as_source_styled_carrier() {
        let document = parsed();
        let skeletons = document.target_skeletons_v1().unwrap();
        let unit = &skeletons.units[0];
        let mut roots = unit.source_nodes.clone();
        fn take_code(nodes: &mut [DocxTargetNodeV1]) -> Option<DocxTargetNodeV1> {
            for node in nodes {
                if let DocxTargetNodeV1::Container { children, kind, .. } = node {
                    if *kind == DocxTargetContainerKindV1::Run {
                        if let Some(index) = children
                            .iter()
                            .position(|node| matches!(node, DocxTargetNodeV1::OpaqueCode { .. }))
                        {
                            return Some(children.remove(index));
                        }
                    }
                    if let Some(code) = take_code(children) {
                        return Some(code);
                    }
                }
            }
            None
        }
        let code = take_code(&mut roots).expect("fixture point code");
        roots.push(code);
        annotate_target_intervals(unit, &mut roots).unwrap();
        verify_graph(unit, &roots).unwrap();
        let canonical = encode_nodes_from_catalogs(
            &roots,
            &unit.containers,
            &unit.opaque_codes,
            &unit.fixed_anchors,
            &unit.fixed_occurrences,
        )
        .unwrap();
        decode_docx_target_fragment_v1(
            unit,
            canonical.as_bytes(),
            &DocxTargetCodecLimitsV1::default(),
        )
        .unwrap();
    }

    #[test]
    fn target_graph_digest_matches_independent_oracle_fixture() {
        let case: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../tests/fixtures/docx-target-graph/target-graph-digest-v1.json"
        ))
        .unwrap();
        let context = DocxTargetAuthoringContextV1 {
            segment_id: Uuid::parse_str(case["segment_id"].as_str().unwrap()).unwrap(),
            expected_segment_revision: 1,
            document_epoch: Uuid::parse_str(case["document_epoch"].as_str().unwrap()).unwrap(),
            source_graph_sha256: case["source_graph_sha256"].as_str().unwrap().into(),
            target_skeleton_sha256: case["target_skeleton_sha256"].as_str().unwrap().into(),
        };
        assert_eq!(
            target_graph_digest(&context, true, case["canonical_target"].as_str().unwrap())
                .unwrap(),
            case["expected_target_graph_sha256"].as_str().unwrap()
        );
    }

    #[test]
    fn stale_identity_and_failed_write_leave_existing_destination_untouched() {
        let document = parsed();
        let skeletons = document.target_skeletons_v1().unwrap();
        let unit = &skeletons.units[0];
        let mut stale = context(unit);
        stale.source_graph_sha256 = "00".repeat(32);
        assert_eq!(
            author_docx_target_v1(&stale, unit, DocxTargetIntentV1::Unset).unwrap_err(),
            DocxTargetError::StaleSourceGraph
        );

        let coverage = document
            .verify_target_coverage_v1(
                &skeletons,
                &snapshots(&skeletons, DocxTargetStateV1::Absent),
                DocxTargetCodecLimitsV1::default(),
            )
            .unwrap();
        let mut wrong = coverage.clone();
        wrong.package_sha256 = "00".repeat(32);
        let directory = tempfile::tempdir().unwrap();
        let output = directory.path().join("sentinel.docx");
        fs::write(&output, b"SENTINEL").unwrap();
        assert!(document
            .write_target_document_v1(&output, &skeletons, &wrong)
            .is_err());
        assert_eq!(fs::read(output).unwrap(), b"SENTINEL");
    }
}
